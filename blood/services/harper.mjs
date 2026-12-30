// Bind the pinned WebAssembly API to the editor's framed stdio. The
// only file input is Harper's own full module. No user paths or network.
import { openAsBlob } from "node:fs"
import { createBinaryModuleFromUrl, LocalLinter, Dialect, SuggestionKind } from "harper.js"
import { binary } from "harper.js/binary"
import { readMessages, utf8Spans } from "./messages.mjs"

// Stream the installed file instead of parsing a 26 MiB base64 data URL.
// A file-backed blob keeps Unicode and spaces in .app paths intact and
// avoids opening a second (slim) module as part of the full loader.
async function loadHarper() {
    const file = await openAsBlob(new URL(binary.url), { type: "application/wasm" })
    const url = URL.createObjectURL(file)
    try {
        const module = createBinaryModuleFromUrl(url, "full")
        await module.setup()
        return module
    } finally {
        URL.revokeObjectURL(url)
    }
}

const engine = await loadHarper()
let linter
let configuration
async function configure(options) {
    const instance = new LocalLinter({
        binary: engine, dialect: options.american ? Dialect.American : Dialect.British,
    })
    try {
        await instance.setup()
        const defaults = await instance.getLintConfig()
        for (const key of Object.keys(options.rules)) {
            if (!Object.hasOwn(defaults, key)) throw new Error("Unknown rule")
        }
        await instance.setLintConfig({ ...defaults, ...options.rules })
        if (options.words.length) await instance.importWords(options.words)
        return instance
    } catch (error) {
        await instance.dispose()
        throw error
    }
}

async function check({ text, options, markdown }) {
    const fingerprint = JSON.stringify(options)
    if (configuration !== fingerprint) {
        const previous = linter
        linter = await configure(options)
        configuration = fingerprint
        await previous?.dispose()
    }
    const lints = await linter.lint(text, { language: markdown ? "markdown" : "plaintext" })
    const result = []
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
            result.push({ kind, message: lint.message(), span: {start, end}, suggestions })
        } finally { lint.free() }
    }
    utf8Spans(text, result)
    return result
}

for await (const {id, params} of readMessages(process.stdin, 16 * 1024 * 1024)) {
    let body
    try {
        body = JSON.stringify({ id, result: await check(params) })
    } catch {
        body = JSON.stringify({ id, error: "Harper failed. Check rule names and the dictionary." })
    }
    process.stdout.write("Content-Length: " + Buffer.byteLength(body) + "\r\n\r\n" + body)
}
