import Foundation

// Linked only into out/ttt-fixtures. A disposable status path lets a running
// window observe a download completing or Apple Intelligence being disabled.
enum AppleFixture {
    static var status: String {
        let env = ProcessInfo.processInfo.environment
        if let path = env["TTT_APPLE_FIXTURE_PATH"] {
            return (try? String(contentsOfFile: path, encoding: .utf8)) ?? "unavailable"
        }
        return env["TTT_APPLE_FIXTURE_STATUS"] ?? "ineligible"
    }

    static func reply(_ rules: String, _ input: String) async -> [String: String] {
        let env = ProcessInfo.processInfo.environment
        guard let body = try? JSONSerialization.jsonObject(with: Data(input.utf8)) as? [String: Any],
              !input.contains("fixture-canary-do-not-echo") else { return ["status": "failed"] }
        if let delay = env["TTT_APPLE_FIXTURE_WAIT"], let ms = UInt64(delay), ms < 6000 {
            try? await Task.sleep(nanoseconds: ms * 1_000_000)
        }
        if let result = env["TTT_APPLE_FIXTURE_ERROR"] { return ["status": result] }
        if rules.contains("Git commit message"), let files = body["files"] as? [[String: String]], !files.isEmpty {
            if env["TTT_APPLE_FIXTURE_LIMIT"] == "yes" {
                if files.contains(where: { !$0["patch", default: ""].isEmpty }) { return ["status": "context"] }
                if body["abbreviated"] as? Bool != true { return ["status": "failed"] }
            }
            return ["status": "ok", "text": "Clarify the proof of the heat equation"]
        }
        guard rules.contains("replacement"), let task = body["instruction"] as? String,
              !task.isEmpty, let target = body["target"] as? String else { return ["status": "failed"] }
        if target == "replace" && body["selection"] as? String == "We make use of $r$ to indicate the radius." {
            return ["status": "ok", "text": "We write $r$ for the radius."]
        }
        return ["status": "ok", "text": "Let the initial data be smooth."]
    }
}
