// What the windows and the menu bar panel show, and when to speak up.
//
// The watcher (a separate process) does all the sampling. The app reads its
// history with `mdif status` every ten minutes and whenever someone looks
// (the panel opens, a window comes forward), which costs a few milliseconds,
// so the menu bar item stays within the budget the watcher keeps. The
// free-space series is read only while someone looks. Suggestions and tweaks
// measure folders and take seconds, so they are only computed then too.

import AppKit
import Combine
import Network
import UserNotifications

@MainActor
final class Monitor: ObservableObject {
    @Published private(set) var status: Status?
    @Published private(set) var statusError: String?
    /// The free-space series and what grew and wrote in the last day.
    @Published private(set) var detail: ForecastDetail?
    /// Why the series couldn't be read, when they couldn't.
    @Published private(set) var detailError: String?
    @Published private(set) var suggestions: [Suggestion]? { didSet { placed = nil } }
    @Published private(set) var tweaks: [TweakInfo]?
    /// What is never suggested for deleting, cleaning or moving.
    @Published private(set) var kept: [Kept]?
    /// Clean-ups under way, by their first path.
    @Published private(set) var cleaning: Set<String> = []
    @Published private(set) var measuring = false
    /// Clean-ups the watcher does once a day, when they're on.
    @Published private(set) var tidies: [Tidy]?
    /// Time Machine: the backups, the snapshots, and (once its page was
    /// open) the folders.
    @Published private(set) var timeMachine: TimeMachineReport?
    @Published private(set) var timeMachineLoading = false
    /// Folders being kept out of the backups or let back in.
    @Published private(set) var backupChanging: Set<String> = []
    @Published private(set) var backupStarting = false
    private var timeMachineAt: Date?
    /// Changes made here to what Time Machine skips, and a full look asked
    /// for while one ran: a look that ends after either looks again.
    private var timeMachineChanges = 0
    private var timeMachineAgain = false
    /// Being switched or run, by id.
    @Published private(set) var tidyBusy: Set<String> = []
    /// Where the space goes, from a whole-disk scan `mdif` caches.
    @Published private(set) var space: SpaceReport? { didSet { placed = nil } }
    @Published private(set) var spaceMeasuring = false
    @Published private(set) var spaceError: String?
    #if !APP_STORE
    /// Tweaks applied or undone here that no measurement has read since: the
    /// switch shows the new state meanwhile.
    @Published private(set) var tweaksChanging: [String: Bool] = [:]
    /// Tweaks being applied or undone now (the dry run, the question, the
    /// change): their switch waits.
    @Published private(set) var tweaksBusy: Set<String> = []
    /// When one was last applied or undone here.
    private var tweakChanged = Date.distantPast
    #endif
    private var measureAgain = false
    @Published private(set) var lastRefresh: Date?

    #if APP_STORE
    /// Taken up first: every `mdif`, the watcher's too, inherits it.
    let access = DiskAccess()
    #endif
    let watcher = WatcherService()
    let settings = AppSettings()
    #if !APP_STORE
    lazy var updates = Updater(settings: settings)
    #endif

    private var timer: Timer?
    private var measuredAt: Date?
    private var lookObserver: NSObjectProtocol?
    private var wakeObserver: NSObjectProtocol?
    private var menuObserver: NSObjectProtocol?
    private var watcherChanges: AnyCancellable?
    private var refreshing = false
    /// After a wake the watcher's last sample is old until its next one, so
    /// it isn't called stuck until it has had time to take one.
    private var wokeAt = Date()
    /// Whether macOS will show our notifications; until it will, nothing
    /// counts as announced.
    private var notificationsAllowed = false

    static let refreshEvery: TimeInterval = 600
    static let measureEvery: TimeInterval = 600

    init() {
        AppDelegate.monitor = self
        // The menu reads the watcher's state through the monitor.
        watcherChanges = watcher.objectWillChange.sink { [weak self] _ in
            self?.objectWillChange.send()
        }
        let t = Timer(timeInterval: Self.refreshEvery, repeats: true) { [weak self] _ in
            Task { @MainActor in await self?.refresh() }
        }
        t.tolerance = 120
        RunLoop.main.add(t, forMode: .common)
        timer = t
        // A window or the menu bar panel came forward: someone is looking.
        lookObserver = NotificationCenter.default.addObserver(
            forName: NSWindow.didBecomeKeyNotification, object: nil, queue: .main
        ) { [weak self] _ in
            Task { @MainActor in self?.viewed() }
        }
        // The menu bar menu opened (it's a menu, no window comes forward):
        // what it says is read again if it's older than half a minute, and
        // shows in the open menu as it comes.
        menuObserver = NotificationCenter.default.addObserver(
            forName: NSMenu.didBeginTrackingNotification, object: nil, queue: .main
        ) { [weak self] _ in
            Task { @MainActor in
                guard let self, self.lastRefresh.map({ Date().timeIntervalSince($0) > 30 }) ?? true else { return }
                await self.refresh()
            }
        }
        wakeObserver = NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.didWakeNotification, object: nil, queue: .main
        ) { [weak self] _ in
            Task { @MainActor in self?.wokeAt = Date() }
        }
        #if APP_STORE
        watcher.resume()
        #else
        watcher.restartIfUpdated()
        #endif
        #if !APP_STORE
        // Sparkle's daily schedule starts with it, not when a window asks.
        _ = updates
        #endif
        Task { await refresh() }
    }

    // MARK: - Reading the history

    func refresh() async {
        guard !refreshing else { return }
        refreshing = true
        defer { refreshing = false }
        let n = await UNUserNotificationCenter.current().notificationSettings()
        let allowed = [.authorized, .provisional].contains(n.authorizationStatus)
        if allowed != notificationsAllowed || lastRefresh == nil {
            // 0 not asked yet, 1 denied, 2 allowed, 3 provisional.
            log.notice("notification authorization status \(n.authorizationStatus.rawValue)")
        }
        notificationsAllowed = allowed
        do {
            let s = try await Core.json(Status.self, ["status"], timeout: 60)
            status = s
            statusError = nil
            log.info("status: \(s.avail) free, alert \(s.alert.rawValue, privacy: .public), \(s.incidents.count) incidents, \(s.history.samples) samples")
            speakUp(about: s)
        } catch {
            statusError = error.localizedDescription
        }
        #if !APP_STORE
        // What the backups tidy kept out by itself since: read while it's on
        // (or not known yet), and only when it can be said.
        if settings.notificationsEnabled, notificationsAllowed,
           tidies?.first(where: { $0.id == "backups" })?.on ?? true {
            await loadTidies()
            announceKeptOut()
        }
        #endif
        lastRefresh = Date()
        watcher.refresh()
        #if !APP_STORE
        Task { await updateKnowledge() }
        #endif
    }

    #if !APP_STORE
    /// Whether the connection now costs traffic (a phone's hotspot, Low
    /// Data Mode), as Network says.
    private static func metered() async -> Bool {
        final class Once: @unchecked Sendable { var done = false }
        let once = Once()
        let queue = DispatchQueue(label: "mydiskisfull.metered")
        return await withCheckedContinuation { c in
            let m = NWPathMonitor()
            m.pathUpdateHandler = { path in
                guard !once.done else { return }
                once.done = true
                m.cancel()
                c.resume(returning: path.isExpensive || path.isConstrained)
            }
            m.start(queue: queue)
        }
    }

    /// Once a day, a newer list of what's known about folders, unless
    /// Settings turned that off. It goes by itself: what's named and said
    /// from it shows when the disk is measured next.
    private func updateKnowledge() async {
        let d = UserDefaults.standard
        guard d.bool(forKey: "knowledgeUpdates") else { return }
        if let last = d.object(forKey: "knowledgeChecked") as? Date,
           Date().timeIntervalSince(last) < 86_400 { return }
        // Not over a phone's hotspot or in Low Data Mode: it waits for
        // another connection.
        guard !(await Self.metered()) else { return }
        // Set first, so the refreshes meanwhile don't start one each.
        d.set(Date(), forKey: "knowledgeChecked")
        do {
            let u = try await Core.json(KnowledgeUpdate.self, ["knowledge", "update"], timeout: 60)
            if u.newer { log.notice("knowledge: version \(u.version), \(u.folders) folders") }
        } catch {
            // Offline, say: tried again in an hour, not a day.
            d.set(Date().addingTimeInterval(-86_400 + 3_600), forKey: "knowledgeChecked")
            log.info("knowledge: \(error.localizedDescription, privacy: .public)")
        }
    }
    #endif

    /// Everything read again now, the whole-disk measure too: Refresh (⌘R).
    func refreshAll() {
        Task {
            measuredAt = nil
            await refresh()
            await loadDetail()
            await measure()
            await loadTidies()
            await loadSpace(refresh: true)
        }
    }

    /// When a window last came forward: the main window reads free space
    /// often for a while after.
    private(set) var lookedAt = Date()

    /// Someone is looking: make what they see current.
    func viewed() {
        lookedAt = Date()
        if lastRefresh.map({ Date().timeIntervalSince($0) > 30 }) ?? true {
            Task {
                await refresh()
                await loadDetail()
            }
        } else if detail == nil {
            Task { await loadDetail() }
        }
        if measuredAt.map({ Date().timeIntervalSince($0) > Self.measureEvery }) ?? true {
            Task { await measure(automatic: true) }
        }
        #if !APP_STORE
        // Whether backups keep failing, for Needs Attention: a second's look.
        if timeMachineAt.map({ Date().timeIntervalSince($0) > Self.measureEvery }) ?? true {
            timeMachineAt = Date()
            Task { await loadTimeMachine(quick: true) }
        }
        #endif
    }

    /// The series behind the charts, from the same history: milliseconds.
    func loadDetail() async {
        do {
            detail = try await Core.json(ForecastDetail.self, ["forecast", "--series"], timeout: 60)
            detailError = nil
        } catch {
            // Stopped for a newer one (the page's task): that one says.
            if !Task.isCancelled { detailError = error.localizedDescription }
        }
    }

    /// Suggestions and tweaks, which size the folders they're about: half a
    /// minute of CPU or more. `automatic`: nobody asked, so with the last
    /// ones on screen meanwhile it runs at background priority, out of the
    /// way of whatever the Mac is doing.
    func measure(automatic: Bool = false) async {
        // Asked for while one runs, which may have started before a change:
        // it runs again once that one is done. Not when nobody asked (a
        // window came forward): the one running is as new.
        guard !measuring else {
            if !automatic { measureAgain = true }
            return
        }
        measuring = true
        defer { measuring = false }
        var behind = automatic && suggestions != nil
        // Nobody asked: no privacy prompt, which nobody would answer. Run
        // again, it was asked for.
        var unattended = automatic
        repeat {
            measureAgain = false
            let qos: QualityOfService = behind ? .background : .userInitiated
            let timeout: TimeInterval = behind ? 900 : 120
            let quiet = unattended ? ["--unattended"] : []
            behind = false
            unattended = false
            #if APP_STORE
            // Its tweaks are only advice: no need to read other apps' settings.
            // Asked again meanwhile (a clean-up done since it started): what
            // it found may be cleaned already, and the next run says.
            if let sg = try? await Core.json([Suggestion].self, ["suggest"] + quiet, timeout: timeout, qos: qos),
               !measureAgain {
                suggestions = notKept(sg)
            }
            #else
            let started = Date()
            async let t = try? Core.json([TweakInfo].self, ["tweaks"] + quiet, timeout: timeout, qos: qos)
            async let s = try? Core.json([Suggestion].self, ["suggest"] + quiet, timeout: timeout, qos: qos)
            let (tw, sg) = await (t, s)
            // Read before a tweak changed, it would put back the old state.
            if let tw, started > tweakChanged {
                tweaks = tw
                tweaksChanging = [:]
            }
            // Asked again meanwhile (a clean-up done since it started): what
            // it found may be cleaned already, and the next run says.
            if let sg, !measureAgain { suggestions = notKept(sg) }
            #endif
            measuredAt = Date()
        } while measureAgain
    }

    // MARK: - Where the space goes

    /// A scan younger than this is shown as it is.
    static let spaceMaxAge: Int = 6 * 3600

    /// The breakdown; `refresh` measures again (a minute or two for a full
    /// disk, on every core). Otherwise the last measurement shows at once,
    /// and if it's old it's measured again behind it at background priority:
    /// nobody is waiting for that one, so it waits for whatever the Mac is
    /// doing, on the efficiency cores.
    ///
    /// Run in a task of its own, which a page that opened it can't cancel:
    /// leaving the page would stop the measure (Core.run stops a command
    /// whose task is cancelled), and the next visit start it from nothing.
    func loadSpace(refresh: Bool = false) async {
        await Task { await measureSpace(refresh: refresh) }.value
    }

    private func measureSpace(refresh: Bool) async {
        guard spaceReadable else { return }
        // Asked for while one runs (a clean-up patched the kept one): read
        // again once that one is done, which kept it with the clean-up in.
        guard !spaceMeasuring else {
            spaceAgain = true
            return
        }
        spaceMeasuring = true
        defer { spaceMeasuring = false }
        await readSpace(refresh: refresh)
        while spaceAgain {
            spaceAgain = false
            await readSpace(refresh: false)
        }
    }

    /// Read again once the measure under way is done.
    private var spaceAgain = false
    /// Reads of the kept breakdown started: only the last one counts.
    private var keptReads = 0

    /// The kept breakdown as it is now, shown at once: `mdif clean` has
    /// patched what it changed into it, and it goes by what you keep now.
    /// Read beside a measure under way, not after it: the whole disk at
    /// background priority can take many minutes, and what's gone would
    /// stay listed, button and all, as if nothing had been done.
    func showKeptSpace() async {
        guard spaceReadable, space != nil else { return }
        // The one under way may end without it: read once more then.
        if spaceMeasuring { spaceAgain = true }
        keptReads += 1
        let read = keptReads
        guard let kept = try? await Core.json(SpaceReport.self, ["space", "--cached"], timeout: 60,
                                              qos: .userInitiated),
              // One started since saw what was cleaned after this one.
              read == keptReads,
              // Not over one measured meanwhile.
              kept.measured >= space?.measured ?? 0 else { return }
        space = kept
    }

    /// What a measure found, unless something changed while it ran (cleaned,
    /// kept): it may be from before, and would put back what's gone. The
    /// read that follows (`spaceAgain`) says.
    private func showMeasured(_ r: SpaceReport) {
        if space == nil || !spaceAgain { space = r }
    }

    private func readSpace(refresh: Bool) async {
        do {
            if refresh {
                showMeasured(try await Core.json(SpaceReport.self, ["space", "--refresh"], timeout: 900,
                                                 qos: .userInitiated))
            } else {
                // However old; measured now only if there's none.
                let last = try await Core.json(SpaceReport.self, ["space", "--max-age", "\(Int32.max)"],
                                               timeout: 900, qos: .userInitiated)
                showMeasured(last)
                // Measured again behind it: nobody is waiting, nor there to
                // answer a privacy prompt.
                // Or partly: a clean-up in a folder too big to measure again
                // in a moment.
                if last.partial == true {
                    showMeasured(try await Core.json(SpaceReport.self, ["space", "--refresh", "--unattended"],
                                                     timeout: 3600, qos: .background))
                } else if Int64(Date().timeIntervalSince1970) - last.measured > Int64(Self.spaceMaxAge) {
                    showMeasured(try await Core.json(SpaceReport.self,
                                                     ["space", "--max-age", "\(Self.spaceMaxAge)", "--unattended"],
                                                     timeout: 3600, qos: .background))
                }
            }
            spaceError = nil
        } catch {
            spaceError = error.localizedDescription
        }
    }

    /// Changes what raises a notification (`mdif alerts set`), then reads
    /// the status, which carries it.
    func setAlert(_ key: String, _ value: String) {
        Task {
            do {
                _ = try await Core.json(AlertSettings.self, ["alerts", "set", key, value], timeout: 30)
            } catch {
                log.error("alerts set \(key, privacy: .public): \(error.localizedDescription, privacy: .public)")
            }
            await refresh()
        }
    }

    /// `quick`: the backups and the snapshots only, in a second; the
    /// folders keep what the last full look found.
    /// In a task of its own, as `loadSpace` is: leaving the page doesn't
    /// stop the full look.
    func loadTimeMachine(quick: Bool = false) async {
        await Task { await lookAtTimeMachine(quick: quick) }.value
    }

    private func lookAtTimeMachine(quick: Bool) async {
        guard !timeMachineLoading else {
            // A full look asked for meanwhile (after a change) is one
            // more, once this one ends, not none.
            if !quick { timeMachineAgain = true }
            return
        }
        timeMachineLoading = true
        defer { timeMachineLoading = false }
        var quick = quick
        while true {
            timeMachineAgain = false
            let changes = timeMachineChanges
            // The quick look runs when a window comes forward: nobody there to
            // answer a privacy prompt.
            let args = ["timemachine"] + (quick ? ["--quick", "--unattended"] : [])
            guard let r = try? await Core.json(TimeMachineReport.self, args, timeout: 180) else { return }
            // A folder kept out or let in while it looked: what it read may
            // be from before, and would undo what's shown. Looked again.
            if changes != timeMachineChanges || timeMachineAgain {
                quick = quick && !timeMachineAgain
                continue
            }
            if quick, let full = timeMachine, !full.rebuildable.isEmpty || !full.changes.isEmpty {
                timeMachine = r.with(changes: full.changes, rebuildable: full.rebuildable)
            } else {
                timeMachine = r
            }
            return
        }
    }

    #if !APP_STORE
    /// Keeps folders out of Time Machine's backups, or lets them back in
    /// (`mdif timemachine exclude|include`, which checks each again).
    func setBackedUp(_ paths: [String], _ backedUp: Bool) {
        let paths = paths.filter { !backupChanging.contains($0) }
        guard !paths.isEmpty else { return }
        backupChanging.formUnion(paths)
        Task {
            defer { backupChanging.subtract(paths) }
            do {
                let r = try await Core.json(BackupExclusion.self,
                                            ["timemachine", backedUp ? "include" : "exclude"] + paths, timeout: 120)
                if !r.refused.isEmpty {
                    Notices.shared.post(ok: false, backedUp ? "Not backed up again" : "Not kept out",
                                        r.refused.map { "• \($0.why)" }.joined(separator: "\n"))
                }
                timeMachineChanges += 1
                timeMachine = timeMachine?.marking(r.done, backedUp: backedUp)
                // Those kept out weren't measured: their sizes, now.
                if backedUp, !r.done.isEmpty { await loadTimeMachine() }
            } catch {
                Notices.shared.post(ok: false, "Nothing was changed", error.localizedDescription)
            }
        }
    }

    /// Back Up Now, as in Time Machine's menu.
    func backUpNow() {
        guard !backupStarting else { return }
        backupStarting = true
        Task {
            defer { backupStarting = false }
            let r = try? await Core.json(BackupStarted.self, ["timemachine", "back-up"], timeout: 60)
            if r?.started != true {
                Notices.shared.post(ok: false, "Time Machine didn't start", r?.why ?? "mdif couldn't ask it.")
            }
            await loadTimeMachine(quick: true)
        }
    }
    #endif

    func loadTidies() async {
        if let list = try? await Core.json(TidyList.self, ["tidy"], timeout: 30) {
            tidies = list.tidies
        }
    }

    #if !APP_STORE
    /// Turns one on or off; `mdif tidy` prints the list as it is then.
    func setTidy(_ id: String, on: Bool) {
        guard !tidyBusy.contains(id) else { return }
        tidyBusy.insert(id)
        Task {
            defer { tidyBusy.remove(id) }
            do {
                tidies = try await Core.json(TidyList.self, ["tidy", on ? "on" : "off", id], timeout: 30).tidies
            } catch {
                Notices.shared.post(ok: false, "Couldn't change it", error.localizedDescription)
            }
        }
    }

    /// Runs one now, instead of waiting for the watcher's daily turn.
    func tidyNow(_ id: String) {
        guard !tidyBusy.contains(id) else { return }
        tidyBusy.insert(id)
        Task {
            defer { tidyBusy.remove(id) }
            let r: TidyRun
            do {
                r = try await Core.json(TidyRun.self, ["tidy", "run", id], timeout: 1800)
            } catch {
                Notices.shared.post(ok: false, "Nothing was tidied", error.localizedDescription)
                return
            }
            // Said here, so not announced again as news.
            if id == "backups" {
                UserDefaults.standard.set(NSNumber(value: Int64(Date().timeIntervalSince1970)),
                                          forKey: Keys.keptOut)
            }
            var lines: [String] = []
            if id == "backups" {
                // Nothing is freed: folders are kept out of the backups.
                lines.append(r.done.isEmpty ? "Every build folder and cache was kept out already."
                             : "Kept \(r.done.count) folder\(r.done.count == 1 ? "" : "s") out of Time Machine.")
            } else {
                lines.append(r.done.isEmpty ? "Nothing needed tidying." : "The disk has \(Format.bytes(r.freed)) more free.")
            }
            if !r.failed.isEmpty {
                lines.append("Not done:\n" + r.failed.map { "• \($0.why)" }.joined(separator: "\n"))
            }
            Notices.shared.post(ok: !r.done.isEmpty || r.failed.isEmpty,
                                r.done.isEmpty ? "All tidy" : "Tidied", lines.joined(separator: "\n"),
                                stays: !r.failed.isEmpty)
            await loadTidies()
            if id == "backups" { await loadTimeMachine() }
            if !r.done.isEmpty {
                await showKeptSpace()
                measuredAt = nil
                await refresh()
                await loadSpace()
            }
        }
    }
    #endif

    /// Whether `mdif space` can see the disk. In the App Sandbox, only when
    /// the whole disk was chosen, not one folder.
    var spaceReadable: Bool {
        #if APP_STORE
        access.wholeDisk
        #else
        true
        #endif
    }

    /// Each suggestion goes with the first item it's about (its folder, or
    /// one in it or around it), biggest kinds first, and shows there. Worked
    /// out once for each `space` and `suggestions`, not for every row on
    /// every redraw.
    var placements: [String: Suggestion] {
        if let placed { return placed }
        let out = place()
        placed = out
        return out
    }

    /// `placements` as last worked out; `nil` once either changes.
    private var placed: [String: Suggestion]?

    private func place() -> [String: Suggestion] {
        guard let r = space, let list = suggestions else { return [:] }
        var out: [String: Suggestion] = [:]
        var placed = Set<String>()
        for k in r.kinds {
            // System data has no path: it's about nothing. Nor one you keep:
            // Overview doesn't list it, and what's placed there wouldn't show.
            for i in k.items where !i.path.isEmpty && !i.has("kept") {
                let p = Self.dataless(i.path)
                if let s = list.first(where: { s in
                    guard let sp = s.path.map(Self.dataless), !placed.contains(s.cause) else { return false }
                    // About a folder, cleaning something in it (a merged
                    // worktree among a repo's): about that, not its neighbours.
                    let inside = (s.action?.paths ?? []).map(Self.dataless).filter { $0.hasPrefix(sp + "/") }
                    return (inside.isEmpty ? [sp] : inside).contains { a in
                        a == p || p.hasPrefix(a + "/") || a.hasPrefix(p + "/")
                    }
                }) {
                    out[i.path] = s
                    placed.insert(s.cause)
                }
            }
        }
        return out
    }

    func suggestion(about item: SpaceReport.Item) -> Suggestion? { placements[item.path] }

    /// The suggestion made from an incident: it carries the incident's
    /// button (Restart, Delete).
    func suggestion(for e: Episode) -> Suggestion? {
        suggestions?.first { $0.cause == e.sentence }
    }

    /// Suggestions shown neither with an item nor under Needs Attention.
    var unplacedSuggestions: [Suggestion] {
        let placed = Set(placements.values.map(\.cause))
        let incidents = Set((status?.incidents ?? []).map(\.sentence))
        return (suggestions ?? []).filter { !placed.contains($0.cause) && !incidents.contains($0.cause) }
    }

    /// A path as the home folder sees it: the Data volume's firmlink prefix off.
    private static func dataless(_ p: String) -> String {
        let data = "/System/Volumes/Data"
        return p.hasPrefix(data + "/") ? String(p.dropFirst(data.count)) : p
    }

    // MARK: - What you keep

    /// Kept since the app started: a measurement under way when it was
    /// kept doesn't know yet, so its suggestions are left out here.
    private var keptNow: [String] = []

    private func notKept(_ list: [Suggestion]) -> [Suggestion] {
        list.filter { s in
            !keptNow.contains { k in s.path == k || s.path?.hasPrefix(k + "/") == true }
        }
    }

    func loadKept() async {
        if let k = try? await Core.json([Kept].self, ["keep"]) { kept = k }
    }

    /// Never suggest deleting, cleaning or moving these again.
    func keep(_ paths: [String]) {
        keptNow += paths
        suggestions = suggestions.map(notKept)
        Task {
            do {
                kept = try await Core.json([Kept].self, ["keep", "add"] + paths)
                // No button on what's kept now (`mdif clean` would refuse it).
                await showKeptSpace()
            } catch {
                keptNow.removeAll { paths.contains($0) }
                log.error("keep: \(error.localizedDescription, privacy: .public)")
                // Said, not only logged: it shows again, and may be ticked
                // in Clean Up, as it isn't kept.
                Notices.shared.post(ok: false, "Not kept", error.localizedDescription)
            }
            measuredAt = nil
            await measure()
            if space != nil { await loadSpace() }
        }
    }

    func unkeep(_ k: Kept) {
        keptNow.removeAll { $0 == k.path }
        Task {
            if let list = try? await Core.json([Kept].self, ["keep", "remove", k.entry]) {
                kept = list
                await showKeptSpace()
            }
            measuredAt = nil
            await measure()
            if space != nil { await loadSpace() }
        }
    }

    func tweak(_ id: String) -> TweakInfo? { tweaks?.first { $0.id == id } }

    // MARK: - What the menu bar and the windows show

    var health: Health { Health(status) }

    /// How many things the overview asks someone to look at.
    var attentionCount: Int {
        (status?.incidents.count ?? 0) + undone.count + (watcherProblem == nil ? 0 : 1)
            + (lacksFullDiskAccess ? 1 : 0) + (timeMachine?.backlog == nil ? 0 : 1)
    }

    /// Tweaks this app applied that something undid (none in the App Store
    /// edition, which can't apply them).
    var undone: [AppliedTweak] { Edition.appStore ? [] : status?.tweaks.filter(\.undone) ?? [] }

    var watcherProblem: String? {
        if !watcher.isOn && !watcher.hasCommandLineAgent { return "The watcher is off" }
        let settled = Date().timeIntervalSince(wokeAt) > 2 * Double(max(status?.history.intervalSecs ?? 300, 60))
        // The command-line one may have stopped too (turned off in Login
        // Items, or its mdif gone): it says so by not sampling.
        if let s = status, watcher.isOn || watcher.hasCommandLineAgent, settled, s.history.samples > 0, s.watcherStale() {
            return "The watcher hasn't sampled for \(Format.duration(Int64(Date().timeIntervalSince1970) - (s.history.last ?? 0)))"
        }
        return nil
    }

    #if APP_STORE
    /// In the App Sandbox: no disk chosen yet, so only free space is watched.
    var lacksFullDiskAccess: Bool { !access.granted }

    /// The disk (or a folder) was chosen: everything that reads it starts
    /// again to see it.
    func chooseDisk() {
        guard access.choose() else { return }
        objectWillChange.send()
        watcher.restart()
        measuredAt = nil
        space = nil
        Task {
            await refresh()
            await measure()
            await MapModel.shared.measure()
            await loadSpace(refresh: true)
        }
    }
    #else
    var lacksFullDiskAccess: Bool { status?.access?.fullDiskAccess == false }
    #endif

    /// Something a person should look at.
    var needsAttention: Bool {
        guard let s = status else { return false }
        return !s.incidents.isEmpty || s.alert >= .within3Days || !undone.isEmpty
    }

    /// Free space, next to the icon, once there's an alert. Not the days to
    /// full: a forecast jumps about, what's free doesn't.
    var menuBarText: String? {
        guard let s = status, s.alert > .none else { return nil }
        return Format.bytes(s.avail)
    }

    // MARK: - Notifications

    /// Each incident once, each alert level once per episode, each undone
    /// tweak once. What's over is taken back.
    private func speakUp(about s: Status) {
        // Nothing is recorded as announced unless it could be: what is still
        // open when notifications are allowed is announced then.
        guard settings.notificationsEnabled, notificationsAllowed else { return }
        let d = UserDefaults.standard

        // Incidents.
        let known = Set(d.stringArray(forKey: Keys.incidents) ?? [])
        let open = Set(s.incidents.map(\.id))
        // What Settings → Notifications turned off is still shown, not
        // announced.
        let wanted: (Episode) -> Bool = { e in
            e.incident.kind == .growth ? (s.alerts?.notifyGrowth ?? true) : (s.alerts?.notifyChurn ?? true)
        }
        for e in s.incidents where !known.contains(e.id) && wanted(e) {
            let title: String? = if case .tweak(let id) = e.fix { tweak(id)?.title } else { nil }
            Notifier.incident(e, tweakTitle: title)
        }
        Notifier.withdraw(known.subtracting(open).map { "incident-\($0)" })
        d.set(Array(open), forKey: Keys.incidents)

        // The forecast: up a level, announced; down a level, only after six
        // hours there, so a forecast hovering at a boundary doesn't repeat.
        let notified = Alert(rank: d.integer(forKey: Keys.level))
        let now = Date().timeIntervalSince1970
        if s.alert > notified {
            // Almost full is always said; the forecast only if wanted.
            if s.alert == .low || (s.alerts?.notifyForecast ?? true) {
                Notifier.alert(s)
            }
            d.set(s.alert.rank, forKey: Keys.level)
            d.removeObject(forKey: Keys.lowerSince)
        } else if s.alert < notified {
            let since = d.double(forKey: Keys.lowerSince)
            if since == 0 {
                d.set(now, forKey: Keys.lowerSince)
            } else if now - since > 6 * 3_600 {
                d.set(s.alert.rank, forKey: Keys.level)
                d.removeObject(forKey: Keys.lowerSince)
                if s.alert == .none { Notifier.withdraw(["alert"]) }
            }
        } else {
            d.removeObject(forKey: Keys.lowerSince)
        }

        // Tweaks something undid.
        let undoneKnown = Set(d.stringArray(forKey: Keys.undone) ?? [])
        let undoneNow = Set(undone.map { "\($0.id):\($0.applied)" })
        for t in undone where !undoneKnown.contains("\(t.id):\(t.applied)") {
            Notifier.undone(t)
        }
        // Withdrawn once nothing of that tweak is undone: not when an older
        // record of one undone again is all that went, which would take
        // back the notification just posted (they share an identifier).
        let stillUndone = Set(undone.map(\.id))
        let fixed = undoneKnown.subtracting(undoneNow)
            .compactMap { $0.split(separator: ":").first.map(String.init) }
            .filter { !stillUndone.contains($0) }
        Notifier.withdraw(fixed.map { "undone-\($0)" })
        d.set(Array(undoneNow), forKey: Keys.undone)
    }

    #if !APP_STORE
    /// A run of the backups tidy that kept folders out of Time Machine by
    /// itself, said once. It goes every 6 hours, and keeps out only what
    /// wasn't out yet: a folder of yours named like a cache would otherwise
    /// drop out of the backups with nobody told.
    private func announceKeptOut() {
        guard let t = tidies?.first(where: { $0.id == "backups" }), t.on,
              let last = t.last, last.done > 0 else { return }
        let d = UserDefaults.standard
        let seen = (d.object(forKey: Keys.keptOut) as? NSNumber)?.int64Value ?? 0
        guard last.at > seen else { return }
        d.set(NSNumber(value: last.at), forKey: Keys.keptOut)
        // Old news isn't: a run from before this version, say.
        guard Date().timeIntervalSince1970 - Double(last.at) < 86_400 else { return }
        Notifier.keptOut(count: last.done, paths: last.paths ?? [])
    }
    #endif

    private enum Keys {
        static let incidents = "notified.incidents"
        static let level = "notified.alertLevel"
        static let lowerSince = "notified.alertLowerSince"
        static let undone = "notified.undone"
        /// When the backups tidy run last announced was (Unix seconds).
        static let keptOut = "notified.keptOut"
    }

    // MARK: - Acting on a fix

    func copy(_ command: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(command, forType: .string)
    }

    #if !APP_STORE
    func apply(_ id: String) {
        guard !tweaksBusy.contains(id) else { return }
        tweaksBusy.insert(id)
        Task {
            defer { tweaksBusy.remove(id) }
            await afterTweak(id, await TweakFlow.apply(id), on: true)
        }
    }

    func revert(_ id: String) {
        guard !tweaksBusy.contains(id) else { return }
        tweaksBusy.insert(id)
        Task {
            defer { tweaksBusy.remove(id) }
            await afterTweak(id, await TweakFlow.revert(id, title: tweak(id)?.title ?? id), on: false)
        }
    }

    /// Does a suggestion's clean-up, then measures again; `after`, once it's
    /// done or not (Docker quit, when it was started for it).
    func clean(_ a: CleanAction, after: (() async -> Void)? = nil) {
        guard !a.paths.isEmpty, cleaning.isDisjoint(with: a.paths) else { return }
        // Busy only once it's confirmed: not "Moving to the Trash…" beside
        // the question.
        guard CleanFlow.confirmed(a) else { return }
        cleaning.formUnion(a.paths)
        Task {
            let done = await CleanFlow.run(a)
            // Busy until the breakdown shows it's gone: its button back
            // beside the old size would say nothing was done. Not done, it
            // may have stopped part-way: what's left shows.
            await showKeptSpace()
            cleaning.subtract(a.paths)
            await after?()
            if done { await cleaned([a]) }
        }
    }

    /// Clean Up's rows while it does them: their buttons elsewhere show it.
    func setCleaning(_ paths: [String], _ on: Bool) {
        if on { cleaning.formUnion(paths) } else { cleaning.subtract(paths) }
    }

    /// After clean-ups, once `showKeptSpace` has shown what they left: their
    /// suggestions go, and what they changed is read again.
    func cleaned(_ actions: [CleanAction]) async {
        let gone = actions.map(\.paths)
        suggestions = suggestions?.filter { s in !gone.contains(s.action?.paths ?? []) }
        measuredAt = nil
        await refresh()
        await measure()
        // The whole disk again only if it's due, or what they changed was in
        // a folder too big for `mdif clean` to measure again itself.
        await loadSpace()
        // Snapshots deleted: the Time Machine page lists what's left (a
        // quick look keeps its folders).
        if actions.contains(where: { $0.kind == "snapshots" }), timeMachine != nil {
            await loadTimeMachine(quick: true)
        }
    }

    /// The switch shows the new state at once; the measurement that follows
    /// says how it really is.
    private func afterTweak(_ id: String, _ outcome: TweakFlow.Outcome, on: Bool) async {
        guard outcome != .unchanged else { return }
        tweakChanged = Date()
        if outcome == .done { tweaksChanging[id] = on }
        measuredAt = nil
        await refresh()
        await measure()
    }
    #endif

    // MARK: - Its own cost

    /// CPU this app and the commands it ran have used since it started, in
    /// milliseconds: the About window shows it next to the watcher's.
    var ownCPUms: Double {
        func ms(_ who: Int32) -> Double {
            var u = rusage()
            getrusage(who, &u)
            let t = { (tv: timeval) in Double(tv.tv_sec) * 1000 + Double(tv.tv_usec) / 1000 }
            return t(u.ru_utime) + t(u.ru_stime)
        }
        return ms(RUSAGE_SELF) + ms(RUSAGE_CHILDREN)
    }

    let launched = Date()
}

/// The app's few settings, in its defaults.
final class AppSettings {
    private let d = UserDefaults.standard

    init() {
        d.register(defaults: ["notificationsEnabled": true, "knowledgeUpdates": true, "askAI": true])
    }

    var notificationsEnabled: Bool {
        get { d.bool(forKey: "notificationsEnabled") }
        set { d.set(newValue, forKey: "notificationsEnabled") }
    }

    /// The welcome window was shown.
    var welcomed: Bool {
        get { d.bool(forKey: "welcomed") }
        set { d.set(newValue, forKey: "welcomed") }
    }
}
