import Foundation
#if canImport(FoundationModels)
import FoundationModels
import Observation
#endif

// Swift-only API. The Blood worker owns the request, cancellation and review.
// Only availability is queried in the editor process.
@objc(TTAppleModel)
public final class AppleModel: NSObject {
    #if canImport(FoundationModels) && !TTT_APPLE_FIXTURE
    @MainActor private static var watching = false
    #endif

    // Observation is one-shot. Re-arm on the next status read, after the
    // system publishes the change and only while a window still needs it.
    @MainActor @objc(watch:)
    public static func watch(_ changed: @escaping @Sendable () -> Void) {
        #if canImport(FoundationModels) && !TTT_APPLE_FIXTURE
        if #available(macOS 26, *), !watching {
            watching = true
            let model = SystemLanguageModel.default
            withObservationTracking {
                _ = model.availability
            } onChange: {
                Task { @MainActor in
                    watching = false
                    changed()
                }
            }
        }
        #endif
    }

    @objc public static func status() -> String {
        #if TTT_APPLE_FIXTURE
        return AppleFixture.status
        #elseif canImport(FoundationModels)
        if #available(macOS 26, *) {
            switch SystemLanguageModel.default.availability {
            case .available: return "ready"
            case .unavailable(.deviceNotEligible): return "ineligible"
            case .unavailable(.appleIntelligenceNotEnabled): return "disabled"
            case .unavailable(.modelNotReady): return "preparing"
            case .unavailable: return "unavailable"
            }
        }
        return "older"
        #else
        return "unsupported"
        #endif
    }

    // Pump the worker's main queue until the one asynchronous call returns.
    // The editor can stop this process while the OS is serving the request.
    @MainActor @objc(replyTo:prompt:)
    public static func reply(to instructions: String, prompt: String) -> [String: String] {
        let state = status()
        guard state == "ready" else { return ["status": state] }
        var answer: [String: String]?
        let task = Task { @MainActor in
            #if TTT_APPLE_FIXTURE
            answer = await AppleFixture.reply(instructions, prompt)
            #elseif canImport(FoundationModels)
            if #available(macOS 26, *) {
                answer = await generate(instructions, prompt)
            }
            #endif
            CFRunLoopStop(CFRunLoopGetMain())
        }
        CFRunLoopRunInMode(.defaultMode, 135, false)
        if let answer { return answer }
        task.cancel()
        return ["status": "timeout"]
    }

    #if canImport(FoundationModels) && !TTT_APPLE_FIXTURE
    @available(macOS 26, *)
    private static func generate(_ rules: String, _ input: String) async -> [String: String] {
        let model = SystemLanguageModel.default
        let instructions = Instructions(rules)
        let prompt = Prompt(input)
        do {
            // A recent compiler can target an older SDK. Select the API by
            // framework version and check the running OS separately.
            #if canImport(FoundationModels, _version: 1.4)
            if #available(macOS 26.4, *) {
                let overhead = try await model.tokenCount(for: instructions)
                let count = try await model.tokenCount(for: prompt)
                if overhead + count >= model.contextSize { return ["status": "context"] }
            }
            #endif
            let session = LanguageModelSession(model: model, instructions: instructions)
            #if canImport(FoundationModels, _version: 2)
            let options = GenerationOptions(samplingMode: .greedy)
            #else
            let options = GenerationOptions(sampling: .greedy)
            #endif
            let response = try await session.respond(to: prompt, options: options)
            return ["status": "ok", "text": response.content]
        } catch {
            // NSError descriptions and transcripts can contain parts of the prompt.
            return ["status": failure(error)]
        }
    }

    @available(macOS 26, *)
    private static func failure(_ error: Error) -> String {
        #if canImport(FoundationModels, _version: 2)
        if #available(macOS 27, *) {
            if error is SystemLanguageModel.Error { return "preparing" }
            if let reason = error as? LanguageModelError {
                switch reason {
                case .contextSizeExceeded: return "context"
                case .guardrailViolation, .refusal: return "declined"
                case .unsupportedLanguageOrLocale: return "language"
                case .rateLimited: return "busy"
                case .timeout: return "timeout"
                default: return "failed"
                }
            }
        }
        #endif
        if let reason = error as? LanguageModelSession.GenerationError {
            switch reason {
            case .exceededContextWindowSize: return "context"
            case .assetsUnavailable: return "preparing"
            case .guardrailViolation, .refusal: return "declined"
            case .unsupportedLanguageOrLocale: return "language"
            case .rateLimited, .concurrentRequests: return "busy"
            default: return "failed"
            }
        }
        return "failed"
    }
    #endif
}
