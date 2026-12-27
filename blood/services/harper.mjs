// Bind the pinned upstream WebAssembly API to the editor's framed stdio.
// No paths, network calls, document storage or logging of supplied text.
import { LocalLinter, Dialect, SuggestionKind } from "harper.js"
import { binaryInlined } from "harper.js/binaryInlined"

let linter
let configuration
async function check({ text, options, markdown }) {
    const fingerprint = JSON.stringify(options)
    if (configuration !== fingerprint) {
        const instance = new LocalLinter({
            binary: binaryInlined, dialect: options.american ? Dialect.American : Dialect.British,
        })
        await instance.setup()
        const defaults = await instance.getLintConfig()
        for (const key of Object.keys(options.rules)) {
            if (!Object.hasOwn(defaults, key)) throw new Error("Unknown rule")
        }
        await instance.setLintConfig({ ...defaults, ...options.rules })
        if (options.words.length) await instance.importWords(options.words)
        configuration = fingerprint
        linter = instance
    }
    const lints = await linter.lint(text, { language: markdown ? "markdown" : "plaintext" })
    const result = []
    // Harper.js reports JS string positions. Map all boundaries once to UTF-8.
    const bytes = new Uint32Array(text.length + 1)
    let unit = 0
    let offset = 0
    for (const ch of text) {
        const c = ch.codePointAt(0)
        offset += c < 128 ? 1 : c < 2048 ? 2 : c < 65536 ? 3 : 4
        unit += ch.length
        bytes[unit] = offset
    }
    for (const lint of lints) {
        try {
            if (result.length >= 4096) continue
            const span = lint.span()
            const { start, end } = span
            span.free()
            if (end > text.length || end <= start) continue
            const kind = lint.lint_kind()
            const suggestions = []
            const problem = text.slice(start, end)
            for (const s of lint.suggestions()) {
                try {
                    if (suggestions.length === 8) continue
                    const value = s.kind() === SuggestionKind.Remove ? ""
                        : (s.kind() === SuggestionKind.InsertAfter ? problem : "") + s.get_replacement_text()
                    if (value !== problem && value.length < 4096 && !suggestions.includes(value)) suggestions.push(value)
                } finally { s.free() }
            }
            result.push({ kind, message: lint.message(), span: {start:bytes[start], end:bytes[end]}, suggestions })
        } finally { lint.free() }
    }
    return result
}

let pending = Buffer.alloc(0)
for await (const chunk of process.stdin) {
    pending = pending.length ? Buffer.concat([pending, chunk]) : chunk
    for (;;) {
        const separator = pending.indexOf("\r\n\r\n")
        if (separator < 0 && pending.length < 128) break
        if (separator < 0 || separator > 128) process.exit(1)
        const length = Number(/^Content-Length: (\d+)$/.exec(pending.toString("ascii", 0, separator))?.[1])
        if (!length || length > 16 * 1024 * 1024) process.exit(1)
        const stop = separator + 4 + length
        if (pending.length < stop) break
        const { id, params } = JSON.parse(pending.toString("utf8", separator + 4, stop))
        pending = pending.subarray(stop)
        let body
        try {
            body = JSON.stringify({ id, result: await check(params) })
        } catch {
            body = JSON.stringify({ id, error: "Harper failed. Check rule names and the dictionary." })
        }
        process.stdout.write("Content-Length: " + Buffer.byteLength(body) + "\r\n\r\n" + body)
    }
}
