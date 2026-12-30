// Both helpers consume one JSON message at a time. Keep a complete message
// in its input chunk, or copy each fragment once into a single bounded body.
export async function* readMessages(input, limit) {
    let header = ""
    let length = 0
    let body
    let used = 0
    for await (const chunk of input) {
        let pos = 0
        while (pos < chunk.length) {
            if (!length) {
                header += String.fromCharCode(chunk[pos++])
                if (header.length > 128) throw new Error("Oversized header")
                if (!header.endsWith("\r\n\r\n")) continue
                length = Number(/^Content-Length: (\d+)\r\n\r\n$/.exec(header)?.[1])
                if (!length || length > limit) throw new Error("Invalid message length")
                header = ""
                continue
            }
            if (!body && chunk.length - pos >= length) {
                const end = pos + length
                length = 0
                yield JSON.parse(chunk.toString("utf8", pos, end))
                pos = end
                continue
            }
            body ??= Buffer.allocUnsafe(length)
            const n = Math.min(length - used, chunk.length - pos)
            chunk.copy(body, used, pos, pos + n)
            pos += n
            used += n
            if (used < length) continue
            const message = JSON.parse(body.toString("utf8"))
            body = undefined
            length = used = 0
            yield message
        }
    }
    if (length || header) throw new Error("Incomplete message")
}

// Harper reports UTF-16 boundaries. ASCII offsets are identical. For other
// text, count disjoint prefixes only up to the furthest reported boundary.
export function utf8Spans(text, results) {
    if (!results.length || text.length === Buffer.byteLength(text)) return
    const offsets = new Map()
    for (const {span} of results) {
        offsets.set(span.start, 0)
        offsets.set(span.end, 0)
    }
    let previous = 0
    let bytes = 0
    for (const pos of [...offsets.keys()].sort((a, b) => a - b)) {
        bytes += Buffer.byteLength(text.slice(previous, pos))
        offsets.set(pos, bytes)
        previous = pos
    }
    for (const {span} of results) {
        span.start = offsets.get(span.start)
        span.end = offsets.get(span.end)
    }
}
