// Decodes what `mdif` printed with the app's own models: `kind=path` per
// argument. Built and run by app/check-contract.sh.

import Foundation

func check<T: Decodable>(_ type: T.Type, _ path: String) throws -> T {
    let data = try Data(contentsOf: URL(fileURLWithPath: path))
    return try Wire.decode(type, from: data)
}

@main
enum Contract {
    static func main() {
        var failed = false
        for arg in CommandLine.arguments.dropFirst() {
            let parts = arg.split(separator: "=", maxSplits: 1).map(String.init)
            guard parts.count == 2 else {
                print("usage: contract kind=path ..."); exit(2)
            }
            let (kind, path) = (parts[0], parts[1])
            do {
                let summary: String
                switch kind {
                case "status":
                    let s = try check(Status.self, path)
                    summary = "alert \(s.alert.rawValue), \(s.incidents.count) incidents, \(s.tweaks.count) tweaks"
                case "forecast":
                    let f = try check(ForecastDetail.self, path)
                    summary = "\(f.series?.count ?? 0) points"
                case "suggest":
                    summary = "\(try check([Suggestion].self, path).count) suggestions"
                case "clean":
                    let c = try check(Cleaned.self, path)
                    summary = "\(c.done.count) done, \(c.failed.count) refused"
                case "wouldclean":
                    let c = try check(WouldClean.self, path)
                    summary = "\(c.would.count) would go, \(c.refused.count) refused"
                case "keep":
                    summary = "\(try check([Kept].self, path).count) kept"
                case "tweaks":
                    summary = "\(try check([TweakInfo].self, path).count) tweaks"
                case "apply":
                    summary = "\(try check(TweakApplied.self, path).changes.count) changes"
                case "revert":
                    summary = "\(try check(TweakReverted.self, path).restored.count) restored"
                case "space":
                    let r = try check(SpaceReport.self, path)
                    summary = "\(r.kinds.count) kinds, \(r.kinds.reduce(0) { $0 + $1.items.count }) items"
                case "tidy":
                    summary = "\(try check(TidyList.self, path).tidies.count) tidy-ups"
                case "alerts":
                    _ = try check(AlertSettings.self, path)
                    summary = "alert settings"
                case "tidyrun":
                    let r = try check(TidyRun.self, path)
                    summary = "\(r.done.count) done, \(r.failed.count) failed"
                case "map":
                    let m = try check(DiskMap.self, path)
                    summary = "\(m.scan.root.children?.count ?? 0) top folders"
                case "timemachine":
                    let r = try check(TimeMachineReport.self, path)
                    summary = "\(r.tries.count) tries, \(r.snapshots.count) snapshots, \(r.rebuildable.count) build folders"
                case "knowledge":
                    let u = try check(KnowledgeUpdate.self, path)
                    summary = "version \(u.version), \(u.folders) folders"
                case "question":
                    let q = try check(AskQuestion.self, path)
                    summary = "\(q.name), macOS \(q.macos)"
                case "answer":
                    let a = try check(AskAnswer.self, path)
                    summary = "\(a.name): \(a.known ? "known" : "unknown"), by \(a.by)"
                case "account":
                    let a = try check(ChatGPTAccount.self, path)
                    summary = a.signedIn ? "signed in\(a.plan ? ", on the plan" : "")" : "not signed in"
                case "docker":
                    let r = try check(DockerReport.self, path)
                    summary = r.running ? "\(r.pruned.count) to prune, \(r.unused.count) unused images" : "not running: \(r.why ?? "")"
                case "exclusion":
                    let r = try check(BackupExclusion.self, path)
                    summary = "\(r.done.count) done, \(r.refused.count) refused"
                case "started":
                    let r = try check(BackupStarted.self, path)
                    summary = r.started ? "started" : "not started: \(r.why ?? "")"
                case "signedout":
                    summary = try check(SignedOut.self, path).revoked ? "revoked" : "not revoked"
                default:
                    print("unknown kind \(kind)"); exit(2)
                }
                print("ok    \(kind): \(summary)")
            } catch {
                failed = true
                print("FAIL  \(kind) (\(path)): \(error)")
            }
        }
        exit(failed ? 1 : 0)
    }
}
