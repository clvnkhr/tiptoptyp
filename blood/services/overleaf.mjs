// Sign-in belongs to a dedicated browser profile. Only the selected
// project's main page receives the existing hosted editor bridge.
import {existsSync, lstatSync, mkdirSync, readFileSync, realpathSync} from "node:fs"
import {createHash, randomUUID} from "node:crypto"
import {isAbsolute, join} from "node:path"

const isolated = process.argv[2] === "--isolated"
const source = readFileSync(new URL("../../src/overleaf_bridge.js", import.meta.url), "utf8")
const limit = 16 * 1024 * 1024
const local = new Set(["127.0.0.1", "localhost", "[::1]"])
const known = new Set(["project","document","ack","conflict","presence","file","filepart","status",
    "fileaction","fileaccess","uploadnext","error"])
const commands = new Set(["edit","cursor","open","download","refresh","fileaction","uploadpart","filenext"])
let context, owner, target, epoch, pageKey, generation = 0, stopped = false
let signedOut = false, returned = false
const binding = "ttt_" + randomUUID().replaceAll("-", "")
const identity = binding + "_document"

function send(message) {
    if (stopped) return
    const body = JSON.stringify({...message, generation, epoch})
    const bytes = Buffer.byteLength(body)
    if (bytes > limit + 1024 || process.stdout.writableLength > limit * 2) return void stop(1)
    process.stdout.write("Content-Length: " + bytes + "\r\n\r\n" + body)
}
async function stop(code = 0) {
    if (stopped) return
    stopped = true
    setTimeout(() => process.exit(code), 3000).unref()
    await context?.close().catch(() => {})
    process.exit(code)
}
function fail(message) {
    send({event:"failure", message})
    return stop(1)
}
function project(raw) {
    const u = new URL(raw)
    if (u.username || u.password || u.search || u.hash || !/^\/project\/[0-9a-f]{24}$/.test(u.pathname)) return
    if (isolated && !local.has(u.hostname)) return
    if (u.protocol === "https:" || (u.protocol === "http:" && local.has(u.hostname))) return u
}
function matches(url) {
    return url.origin === target.origin && !url.username && !url.password &&
        (url.pathname === target.pathname || url.pathname === target.pathname + "/")
}
function navigation(frame) {
    if (stopped || frame !== owner.mainFrame()) return
    const url = new URL(frame.url())
    if (matches(url)) return
    pageKey = undefined
    generation++
    const atSite = url.origin === target.origin
    const login = atSite && /^\/login\/?$/.test(url.pathname)
    const dashboard = atSite && /^\/project\/?$/.test(url.pathname)
    if (login) signedOut = true
    send({event:"navigation", state:login ? "login" : dashboard ? "dashboard" : "away"})
    if (dashboard && signedOut && !returned) {
        returned = true
        void owner.goto(target.href, {waitUntil:"commit"}).catch(() => {})
    }
}
function receive({page, frame}, key, value) {
    if (stopped || page !== owner || frame !== owner.mainFrame() || !matches(new URL(frame.url()))) return
    if (typeof key !== "string" || key.length !== 36) return
    if (value === null) {
        if (pageKey === key) return
        pageKey = key
        generation++
        send({event:"navigation", state:"project"})
        return
    }
    if (key !== pageKey) return
    if (typeof value !== "string" || Buffer.byteLength(value) > limit) return fail("Invalid Overleaf event.")
    let data
    try { data = JSON.parse(value) } catch { return fail("Malformed Overleaf event.") }
    if (!data || data.epoch !== epoch || !known.has(data.event)) return fail("Unexpected Overleaf event.")
    if (data.event === "status" && data.state === "connected") signedOut = returned = false
    if (data.event === "presence") {
        if (!Array.isArray(data.peers) || data.peers.length > 128 || value.length > 1048576) return
        for (const peer of data.peers) {
            if (!peer || typeof peer !== "object") return
            // Overleaf uses MD5 to choose a stable hue for each signed-in user.
            if (!peer.user_id) peer.hue = 100
            else if (peer.user_id === data.self_user_id) peer.hue = 200
            else if (typeof peer.user_id === "string" && peer.user_id.length <= 256) {
                const h = createHash("md5").update(peer.user_id).digest().readUInt32BE(0) % 320
                peer.hue = h > 180 && h < 220 ? h + 140 : h
            } else return
        }
    }
    send(data)
}
function initScript() {
    const literal = JSON.stringify
    return '(() => {\n' +
        'if (window.top !== window || location.origin !== ' + literal(target.origin) +
        ' || !' + literal([target.pathname, target.pathname + "/"]) + '.includes(location.pathname)) return;\n' +
        'const key = crypto.randomUUID();\n' +
        'Object.defineProperty(window,' + literal(identity) + ',{value:key});\n' +
        'const emit = window[' + literal(binding) + '].bind(window,key);\n' +
        'void emit(null);\n' +
        'window.ipc = Object.freeze({postMessage(value) {void emit(value);}});\n' +
        'window.tiptoptypOverleafEpoch = ' + epoch + ';\n' + source + '\n})();'
}
function profile(folder, id) {
    if (!isAbsolute(folder) || !/^[0-9a-f]{32}$/.test(id)) throw new Error()
    const root = realpathSync(folder)
    for (const path of [join(root, "overleaf-browser"), join(root, "overleaf-browser", id)]) {
        if (!existsSync(path)) mkdirSync(path, {mode:0o700})
        const st = lstatSync(path)
        if (!st.isDirectory() || st.uid !== process.getuid() || (st.mode & 0o077)) throw new Error()
    }
    return join(root, "overleaf-browser", id)
}
async function start(first) {
    epoch = first.epoch
    if (!Number.isSafeInteger(epoch) || epoch <= 0 || first.command !== "connect" ||
        !(target = project(first.url))) return fail("Check the Overleaf project address.")
    const chrome = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
    ].find(path => existsSync(path))
    if (!chrome) return fail("Install Chrome, Chromium or Brave to connect to Overleaf.")
    const api = await import("playwright-core").catch(() => undefined)
    if (!api) return fail("Install the browser adapter with make services in blood.")
    const folder = profile(first.data, first.profile)
    try {
        context = await api.chromium.launchPersistentContext(folder, {
            executablePath:chrome, headless:isolated, chromiumSandbox:true, acceptDownloads:false,
            viewport:null, timeout:20000, handleSIGTERM:false, handleSIGINT:false, handleSIGHUP:false,
            args:["--disable-background-networking","--no-default-browser-check","--no-first-run"],
        })
    } catch { return fail("Could not start the Overleaf browser. Check whether this profile is already in use.") }
    if (stopped) return void context.close()
    owner = context.pages()[0] ?? await context.newPage()
    owner.on("close", () => { send({event:"closed"}); void stop() })
    owner.on("crash", () => void fail("The Overleaf browser stopped."))
    owner.on("framenavigated", navigation)
    if (isolated) {
        await context.route("**/*", route => {
            const url = new URL(route.request().url())
            return local.has(url.hostname) && url.port === target.port && url.protocol === target.protocol
                ? route.continue() : route.abort()
        })
    }
    await owner.exposeBinding(binding, receive)
    await owner.addInitScript({content:initScript()})
    await owner.goto(target.href, {waitUntil:"commit", timeout:30000})
}
async function deliver(message) {
    if (!owner) return start(message)
    if (message.epoch !== epoch) return
    if (message.command === "disconnect") return stop()
    if (message.command === "reconnect") {
        signedOut = returned = false
        return owner.goto(target.href, {waitUntil:"commit"})
    }
    if (message.generation !== generation || !pageKey || !matches(new URL(owner.url())) ||
        !commands.has(message.command)) return
    await owner.evaluate(({key, identity, command}) => {
        if (window[identity] === key) window.tiptoptypOverleaf?.command(command)
    }, {key:pageKey, identity, command:message})
}
for (const event of ["SIGTERM","SIGINT","SIGHUP"]) process.on(event, () => void stop())
process.stdout.on("error", () => void stop(1))
process.on("unhandledRejection", () => void fail("Overleaf disconnected. Reconnect to try again."))
try {
    let parts = [], size = 0, length = 0
    for await (let bytes of process.stdin) {
        while (bytes.length && !stopped) {
            if (!length) {
                const c = bytes[0]
                bytes = bytes.subarray(1)
                if (size >= 128) throw new Error()
                parts.push(c)
                size++
                if (c !== 10) continue
                const header = Buffer.from(parts).toString("ascii")
                if (!header.endsWith("\r\n\r\n")) continue
                length = Number(/^Content-Length: (\d+)\r\n\r\n$/.exec(header)?.[1])
                if (!length || length > limit * 2) throw new Error()
                parts = []
                size = 0
                continue
            }
            const n = Math.min(length - size, bytes.length)
            parts.push(bytes.subarray(0, n))
            size += n
            bytes = bytes.subarray(n)
            if (size !== length) continue
            const payload = JSON.parse(Buffer.concat(parts, size).toString())
            parts = []
            size = length = 0
            await deliver(payload)
        }
    }
    await stop()
} catch { await fail("Unable to connect to Overleaf. Check the project, browser and profile.") }
