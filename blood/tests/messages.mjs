import assert from "node:assert/strict"
import test from "node:test"
import { readMessages, utf8Spans } from "../services/messages.mjs"

function frame(payload) {
    const body = JSON.stringify(payload)
    return Buffer.from("Content-Length: " + Buffer.byteLength(body) + "\r\n\r\n" + body)
}
async function read(chunks, limit = 2 ** 24) {
    const messages = []
    for await (const message of readMessages(chunks, limit)) messages.push(message)
    return messages
}

test("headers, UTF-8 and adjacent messages may split at any byte", async () => {
    const items = [{text:"🌳, β and 中文"}, {id:4}, {id:5}]
    const bytes = Buffer.concat(items.map(frame))
    for (let at = 0; at <= bytes.length; ++at) {
        assert.deepEqual(await read([bytes.subarray(0, at), bytes.subarray(at)]), items)
    }
    assert.deepEqual(await read([...bytes].map(b => Buffer.from([b]))), items)
    assert.deepEqual(await read([]), [])
})

test("large fragmented body ends in the same chunk as the next frame", async () => {
    const items = [{text:"A".repeat(2 ** 21)}, {id:7}]
    const bytes = Buffer.concat(items.map(frame))
    const chunks = []
    for (let i = 0; i < bytes.length; i += 16384) chunks.push(bytes.subarray(i, i + 16384))
    assert.deepEqual(await read(chunks), items)
})

test("a partial, invalid or excessive frame cannot become a command", async () => {
    for (const input of ["X".repeat(129), "Content-", "Content-Length: 0\r\n\r\n",
                         "Length: 1\r\n\r\n1", "Content-Length: 3\r\n\r\n{}", "Content-Length: 1\r\n\r\n{"]) {
        await assert.rejects(read([Buffer.from(input)]))
    }
    await assert.rejects(read([frame("text")], 5))
    assert.deepEqual(await read([frame("text")], 6), ["text"])
})

test("out-of-order, overlapping and repeated spans count bytes at scalar boundaries", () => {
    for (const text of ["English text", "a🌿e\u0301漢字🦆", "αβγδεζηθ"]) {
        const indices = [0]
        for (const char of text) indices.push(indices.at(-1) + char.length)
        const results = indices.slice(1).map((end, i) => ({span:{start:indices[i >> 1], end}})).reverse()
        const bytes = pos => Buffer.byteLength(text.slice(0, pos))
        const expected = results.map(({span}) => ({span:{start:bytes(span.start), end:bytes(span.end)}}))
        utf8Spans(text, results)
        assert.deepEqual(results, expected)
    }
})
