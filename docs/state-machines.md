# Runtime state machines

This map covers first-party app/runtime Rust, the core crate and embedded browser
controllers. It separates lifecycle control from independent preferences, retained
user drafts, displayed results, immutable input/output and synchronous parser
stacks. Vendored engines implement their own protocols; app adapters still own
admission, cancellation and publication.

## Design decision

Use small domain-owned machines, composed where work can legitimately overlap.
Each exclusive phase owns its required payload. A displayed preview may remain
usable while a newer build fails; a drawing can change while an older recognizer
drains; a remote repository may exist even when attaching it locally fails.
Those facts must not be flattened into one global state or one busy flag.

- UX: retain drafts and good results, admit effects once, make cancellation honest,
  and explain the actual failure without letting stale events change current work.
- DX: named phases and transition methods own identities/resources; contradictory
  flag combinations cannot be constructed. Wire representations are decoded at
  boundaries rather than retained as ambiguous runtime state.
- AX: read-only inspection publishes actual phases and opaque operation/source
  identities. Tests exercise event sequences, not screenshots or transient
  notices as a substitute for completion receipts. No document contents are added
  to state logs.

A typed `Option` owning one complete resource, `Result`, a private queue membership,
or a revision-keyed cache can already be an explicit sum type. Independent
capability/settings flags remain data. Add an enum when it removes an invalid
combination or clarifies a lifecycle, not merely to rename a boolean.

## Transition contract

Asynchronous effects carry the owner, generation, source revision and request
identity available and appropriate to their provider. Validate those identities
before consuming a result or changing source. Unversioned Tinymist compile-status
notifications provide weaker readiness observations: preview follow checks the
service generation and edit time; those notifications do not authorize source
writes. Cancellation, supersession, failure, owner departure and completion are
explicit transitions. Terminal replies are consumed once; an old reply cannot
retire a newer request. Resource release remains RAII-owned and bounded. Retained
display data grants no mutation authority.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Writing: admit exact source and mint save token
    Writing --> Writing: reject competing save / ignore stale receipt
    Writing --> Idle: matching completion or cancellation
    Idle --> Writing: admit next token
```

The shared save gate owns permission to write, while the local/Overleaf/offline
backend owns IO. Their token connects two distinct owners. A receipt still
records committed bytes on its original document; releasing a close continuation
also requires the matching live operation and durable synchronization.

## Document, work and storage

| Owner | Explicit model and contract |
|---|---|
| `core/document`, `document`, `mitex_document` | DocumentKey(owner, epoch, revision), edit transaction, source projection, save request/receipt/status and undo history. Dirty derives from committed source identity. |
| `core/workflow`, `workflow` | Exclusive queued/executing/prompt/dialog phases, token-owned save continuation and source-bound close permission. SaveState Idle/Writing owns SaveOperationId, source key and Local/Overleaf/Offline domain. |
| `app/saves` | Idle/Writing owns both the local worker and PendingSave. Worker metadata and receipt routing cannot be split. Stale terminal replies never release a newer save gate. |
| `app/history_restore` | Idle/Queued/Reading owns undo archive admission. Reading retains one worker and at most the latest waiting ticket. A completed archive applies only to its source key. |
| `app/history_diff` | Computing/Ready/Failed owns a comparison of two retained undo positions for one exact document key. Computing reads immutable backing text on a worker. Closing or replacing the document drops result acceptance. The next live source paint restores keyboard focus for the same document. Neither materializing nor displaying a comparison moves the undo cursor. |
| `core/closing`, `app/lifecycle`, `windowing` | Close approval batches and document lifetimes retain exact page identities until durable departure. The process-close request owns its original document key even after its last tab retires. Background mutations drain before retirement. |
| `app/lifecycle`, `windowing`, `window_host` | Engaged/WaitingUntil/Parked owns the one-minute release of each open document window’s optional services separately from close. Native focus on the document or its own preview and tools keeps it engaged. The root schedules the earliest remaining deadline, including when a secondary window is minimized. Parking leaves the visible source, PDF and diagnostics in place. Exact-key format requests can finish or wait for the restarted TeX formatter. |
| `app/lifecycle::BackgroundActivity` | Engaged, WaitingSince and Parked control each document window independently. The current delay is applied to the original focus-loss time. Disabling parking restores Engaged and releases its captures. Owned preview and controls count as focus. |
| `app/parked_surface`, `app/parked_panes` | Live/Pending/Frozen/Rejected owns a pane's native-pixel image, at most one receipt per exact document, appearance, viewport and physical bounds. Input resumes the live pane in that pass. A canceled receipt cannot replace newer content. The visible PDF and the unsaved document, undo, cursor, scroll and terminal session have independent owners. |
| `frame_monitor` | Typing, focus or a press gives one document or tool viewport the blink deadline. Wheel or zoom input settles it across windows. Expiry, loss of focus or closure also return it to steady. The next existing wakeup paints the steady caret. The monitor schedules no wakeups and continued redraws still reach its diagnostic. |
| `app/activity_panel/failures`, `git::GitPanel` | Activity failures report once while unchanged, including through retries. Leaving the failure state enables a later report. Git publishes admitted action failures before starting queued refreshes. The shell retains completion severity if the initiating window closes. |
| `app/status_overlay` | Recent actions and failures have a bounded presentation lifetime independent of the status bar and history. Pointer hover holds the clock. The visible entries keep their exact remaining time on release, while expired entries stay expired. The paint layer owns no pointer interaction. |
| `worker::LatestJob` | Idle/Running/Failed owns replaceable completion; supersession drops old acceptance, failure is delivered once. |
| `worker::ExclusiveJob` | Idle/Running/Failed owns originating name, shell and completion. Shared Working/Ready/Detached states serialize owner-close/completion races; effects retain a receipt after the owner leaves. |
| `worker/latest_queue` | Open/ SenderClosed/ReceiverClosed owns latest payload. Closing the sender drains one latest item; closing the receiver drops queued data and rejects later sends. |
| `index_jobs` | Each window has at most one queued index request. Check the byte budget before replacing it or cancelling active work. A completion retires only its own request and source. |
| `workspace_service` | Subscription root+generation owns routing; a pending change batch owns its deadline and content/structural payload. One structural scan per flush. |
| `save_transaction`, `save_io` | ExpectedDiskState, SaveIntent, WriteDurability and committed/precommit Result separate failure from committed-but-uncertain writes. Validated paths and leases protect IO. |
| `private_workspace`, `process`, `resource_lock` | Owned temporary directories, child/process-group handles and resource leases define linear cleanup obligations, including partial construction. |
| `resource_repair` | The running task owns component, cancellation and worker. Retained completion messages are independent feedback, not readiness flags. |

## Build, language and preview services

| Owner | Explicit model and contract |
|---|---|
| `compiler/tex` | Idle/Admitted/Running build ownership and bounded direct-pass execution. Start is announced once; repeated engine passes preserve request identity. |
| `compiler/typst` | AwaitingStart/Compiling/Settling/Idle owns revision and terminal publication. A matching start admits a terminal record, and settled output can be published only once. |
| `core/connection`, `core/recovery` | Offline/Starting/Ready connection and bounded running/waiting/exhausted/permanent recovery. Generations belong to live phases; displayed endpoint is independent retained data. |
| `preview`, `core/preview` | Backend/service/content/recovery compose explicitly; canonical Empty/Pending/Ready and resident raster are independent. PreviewTransitionEvent/Effect owns backend handoffs. |
| `tex/session` | Initializing/Ready owns negotiated synchronization and optional OpenDocument(identity+source). No opened source can precede readiness. |
| `tex::TexService` | ProviderState NotReady/Ready/Failed replaces independent readiness/error flags. Provider session handles and current snapshot own subprocess/source identity. The TexLab open-document phase also owns the sent source and reversible label projection for that revision. |
| `ltex` | Worker initialization/document phase, Checking/Suggestions and Current/Superseded validity distinguish safe drain from cancellable suggestion work. The bundled runtime can retire from Quiet after its exact serial finishes and the configured idle timeout elapses. The parked worker keeps the served identity for deduplication and releases its source. A newer snapshot posted during shutdown retains its own source. Retirement keeps the last publication and schedules no editor repaint. |
| `app/ltex` | Stopped/Starting/Ready/Failed service phase; Inactive/AwaitingSnapshot/Unsubmitted/Checking/Complete/Rejected source-check phase. URI, sent version and source identity travel together. Source edits cannot revive a fatal service. Closing the last checkable document or its document window releases the worker. |
| `tinymist` | Initializing/Initialized/StartingPreview/Running subprocess with typed pending requests and generation/deadline admission. Stop and cleanup own their process resources. |
| `writing/cache::ParagraphCache` | Owns the paragraph map, accounted bytes and LRU clock. Only matching text and tokens promote a hit; admission enforces entry/byte limits before cloning, and an oversized replacement cannot retire a retained entry. Checker context, dictionary and rule changes clear this owner together. Pure admission/eviction tests are independent of grammar execution. |
| `tinymist_sync` | Stopped/Active owns generation and open URIs; CurrentDocument Absent/Selected/Opening/Open separates selected source from confirmed service ownership. |
| `app/formatting` | Idle/WaitingForSavedDocument/WaitingForMathDocument/Requested owns exact source key, unique request token and Edit/Save intent. Success and failure require the token and service/source identity, including repeated requests for unchanged source. Completion consumes intent once. Manual-save intent cannot leak into a math-conversion request. |
| `app/preview_follow` | AwaitingCaretAndCompile/AwaitingCaret/AwaitingCompile/Debouncing preserves either event order. Capture the final edit caret once; compilation/readiness events wake work, idle frames do not poll. |
| `liquid_process`, `liquid_runtime` | Available/AwaitingReply/Stopped exchange and Ready/Invalidated model health. One in-flight native request; terminal pipe health remains separate from a final queued reply. |
| `terminal/session` | Typed process status, Collecting/Overflowed replies, Quiet/Pending output-frame coalescing. Process lifetime, visibility and output readiness remain independent. |
| `preview_zoom_snapshot` | Idle/AwaitingSnapshot/Snapshotting/PreparingRaster/DeferredRaster capture ownership and Empty/Awaiting/Deferred(image, scale) admission. The mirror owns its exact native navigation while Loading/Ready and its one-shot retirement while Parked. A reused mirror cancels the old timer. Content process termination retires the matching mirror and buffered captures that still depend on it. Direct captures, raster preparation and admitted pixels keep their separate owners. |
| `pdfium` | Render and Find requests occupy independent latest-wins slots. The worker releases the parsed PDF after ten seconds of quiet and retains its immutable source and page catalog. The next matching request can reopen the reader. Visible textures stay owned by the view. A different PDF retires the old decoder before opening the replacement. |
| `preview_zoom_snapshot.js` | Idle/Scheduled/Capturing/Admitting warming and Idle/Rendering/Handoff native flight own exact capture, renderer and source epoch. Cached pixels remain independent usable display data through newer work. |
| `preview_navigation.js` | Idle/Scheduled/Running/Disposed partial execution, Idle/Geometry/Render demand and owned queued input preserve bounded scheduling. Destination cues own AwaitingLocation/AwaitingVisibility/Displaying and their exact animation callback. |
| `lsp/protocol` | Typed framed requests/results and validated coordinates. Successful formatting `null` normalizes to an empty edit list; JSON-RPC errors stay errors. No-edit success reports “No formatting changes.” |

## Overleaf

| Owner | Explicit model and contract |
|---|---|
| `overleaf/model::Document` | Synced/Draft/Conflicted owns local text and review obligation. Cached/Verified authority belongs to that document. A durable offline Save authorizes forwarding its exact draft, including a conflict-free rebase. Recovery-only and externally changed drafts have no forwarding authority. |
| `overleaf/model::Model` | Unbound/AwaitingTree/Ready project binding and Idle/AwaitingAcknowledgement publication own project/tree/request identity. |
| `app/overleaf::SavePhase` | Idle/AwaitingAcknowledgement/WritingMirror/ForwardingOffline. An outstanding publication owns its server request. A concurrent local write owns its own save token. Either receipt can arrive first. |
| `app/overleaf/files/outbox` | Ready/Waiting/Reconcile serialize creations. The working tree persists local identities across restarts. A new listing binds IDs and verified remote text permits publishing. |
| `app/overleaf/files/deferred` | The session persists structural requests. Only current-session approval and matching server identity permit automatic submission. Changed deletions require review. |
| `app/overleaf/retry` | Idle/Waiting is scoped to one browser epoch. Bounded backoff pauses during sign-in and explicit disconnect. |
| `app/overleaf` mirror receipts | A committed journal head and permission to install source are independent facts. Epoch/root/bound workspace profile own the physical receipt; the login browser may stage a different profile without discarding or claiming it. Queued work captures the bound profile. Exact predecessor comparison advances the physical head even when browser, stale source, rename or hydration admission rejects installation. Repeated writes to one entity retain the first predecessor and final written head; later file failures cannot erase earlier committed receipts. |
| `app/overleaf` staged-login save receipts | A bound offline workspace can finish its own save while another login is open. Each receipt must match the current Overleaf entity/operation and global operation/submitted key. Success acknowledges only that saved snapshot; failure retires only that ticket. Newer edits stay dirty. Passive batch members, browser errors, hydration and navigation retain their separate live-browser fence. |
| `app/overleaf` offline forwarding | Fresh, reconciled document receipts enqueue previously saved drafts. After verification and settled local writes, ForwardingOffline owns one entity and wire request. An exact server acknowledgement retires it and stages a cache and native-baseline update. Conflicts and reconnect retire forwarding; the next connection verifies its own snapshot. No timer retries an uncertain write. |
| `app/overleaf/workspace` | Unrestricted/AwaitingTree/Copying/Ready hydration requires metadata and every current file receipt. Each retained document is editable once it owns a valid local checkpoint. |
| `app/overleaf/offline` | NotRequested/WaitingForProject/Opening/Complete page restoration owns its bounded plan; Idle/Writing/Failed checkpoint writer owns the requested session and avoids idle retry loops. |
| `overleaf/offline` | Optional PendingWrite is write-ahead transaction ownership; matching disk/checkpoint recovery retains committed or predecessor state. An external edit to a previously clean, tracked document queues the saved disk bytes on reopen. Only a fresh server snapshot and a conflict-free merge authorize publication. An existing draft or identity change stays under review. |
| `overleaf/offline`, `mirror::unix` rename effects | Same-ID document moves retain original bytes until the new source and journal commit. Passive source freshness is checked before retargeting/coalescing work. Retirement needs both matching bytes and positively distinct no-follow file identities; a case alias cannot delete the committed target. Verified macOS exclusive metadata renames preserve owned file/folder spelling without overwriting distinct destinations. |
| `overleaf_browser` | PageAuthority Uncommitted/ProjectPage/Browsing admits IPC only from the committed owned page. Recovery Watching/AwaitingReturn/Cancelled preserves explicit navigation intent. |
| `app/overleaf` browser UI | Closed/Creating/Ready(native browser)/Failed owns native creation. Authentication Unchallenged/Required/ReturnAttempted/RequiredAfterReturn preserves the automatic-return budget. Idle/Awaiting(epoch) project adoption is one-shot; browser visibility is independent. |
| `app/overleaf/review` | Unrequested/Computing(revision, job, previous)/Ready/Failed comparison, with Current/Stale review validity. Failed comparisons latch by revision; prior comparison remains readable without granting acceptance. |
| `app/overleaf/files` | Idle/Editing/Submitting/Uncertain owns dialog and exact mutation receipt. Locked/Writable(epoch) is independent authenticated capability. Timeout and disconnection retain uncertain intent without retry; fresh capability permits reconciliation. |
| `app/overleaf/linking` | Download owns the proposed folder while the remote copy hydrates in a temporary lease. Compare and Review hold an immutable listing and fingerprints. ConfirmForget and resolved Review can each start one Committing job. Cancel drops only the preview. Publishing the descriptor last activates the reviewed journals. Forget removes the binding and keeps the last folder as a suggestion. Reconnecting requires a new comparison, even for an empty folder. |
| `app/overleaf/watch` | A persistent workspace owns observation independently of open tabs and preview mode. Debounce file notifications per root and epoch, and reconcile file stamps on the periodic verification tick. Check the project and login profile before imports and scans. Discard scans superseded by a tree change, notification or local write. Admit new entries through the same checkpoint queue as local creates. A large transfer advances only on a matching request and byte offset. |
| `app/overleaf/follow` | Seek/Follow navigation mode composes Waiting/Opening/At(source, head, camera cue). Opening retires obsolete camera authority; a matching source applies its owned cue once. |
| `overleaf_bridge.js` | Named link/store/socket/bootstrap/open/save/file-operation phases own their receipts. Editing/Sent/Acknowledged/Confirming publication cannot be inferred from independent booleans; uncertain file changes require reconciliation rather than automatic retry. |
| `overleaf/workspace_session`, `presence`, `inbox`, `storage` | Persisted page provenance and peer caches are independent data; bounded mailbox/failure delivery and owned storage leases define authority and cleanup. |

## Editor, review and native interaction

| Owner | Explicit model and contract |
|---|---|
| `app/diagnostic_fix`, `app/liquid` | Idle/Running/Cancelled admission owns exact request/cancellation/progress. Preparing/Ready/Failed/Stale review separates partial display from an acceptable final replacement. Wrong-id replies preserve current work. |
| `app/latexdiff` | Idle/PickerRequested/Picking/Generating/Cancelling owns the request, dialog or process. Cancel drains the owned worker; durable creation is handed off once. |
| `app/table_samples` | Unrequested/NotNeeded/Sampling/Ready/Failed owns sampling; display View is a projection, not independent pending/grid/error fields. |
| `app/citation` | Query/PickerRequested/Picking/Searching/Results/LookingUp/Review/Importing/Imported owns separate search, lookup and import jobs. The picker owns either a bibliography selection or a citation file and its return destination. A submitted search owns its query and source through completion. Results carry ranked paper identities. Lookup loads the selected paper or a single downloaded BibTeX/RIS entry and captures the bibliography snapshot. Back, cancellation and lookup failure return to the same query or ranked results. Review identifies the BibTeX provider and supports Copy. Import writes through the exact reviewed bibliography snapshot and retains a receipt to prevent duplicate submission. |
| `app/tex_documentation` | Idle/Searching/Loaded/Failed owns search/cancel; previous results and online fallback may remain visible after failure. |
| `app/demo`, `app/workspace_creation` | Idle/Picking/Creating owns native picker or creation worker, retaining the originating workspace and editable form. Workspace creation retains its completed result until the active save retires, so an autosave admitted while the form is open keeps its account and completion owner. The deferred chooser retains draft input locally and hands the owner the draft with an explicit selection or submit action. |
| `app/settings_resources`, `downloads` | Idle → Scanning → Ready. Delete enters Confirm for one inventory item. Cancel returns to Ready. Delete files enters Removing, takes the installer lock and checks the snapshot against disk before deleting. Completion refreshes the list. Failed retains the error until Refresh. A new folder or installation invalidates the confirmation. |
| `app/settings_panel`, `windowing` | Form/Json/Help is one mode. A queued Settings destination carries the current view, Help or an exact control target and is consumed once by the root window. Secondary documents request navigation without creating a Settings viewport. JSON and form drafts are independently retained user work; an invalid draft never becomes applied preferences. |
| `font_preview` | Empty/Loading/Ready/Failed owns request and worker. Bounded sample LRU is independent; identical failed requests cannot retry on idle frames, changed requests recover. |
| `explorer` | Closed/Opening/Open owns one-shot width restoration. Queries, section/filter choices and startup-size policy remain independent. |
| `app/find_bar` | Inactive/Requested/Engaged/BlurGrace focus preserves native handoff and sustained external blur. The deferred child edits the controls and returns actions to the document owner, which retains the only search cache. A replacement acts only on the exact document key it was requested against. |
| `app` editor hover | Unrequested/Pending/Complete/Unavailable owns completion authority independently from displayed hover text. Empty results are completed results; duplicate or stale replies cannot repopulate them. |
| `child_view`, `popup_window`, `window_logo`, app popup/rename/modal | PopupFocus tracks AwaitingFocus/Focused/BlurGrace. ModalFocus tracks AwaitingFocus/Focused/Suspended and lets the owner resume a suspended workflow. Unknown OS focus leaves the workflow open. On macOS, AppKit hides floating windows while the app is inactive and restores the existing windows on activation. Popup contents and ownership stay live. Status History paints and updates selection in its own viewport, and reports a dismissal to the owner once. |
| `app/table_editor` | Closed/Selected/Editing boundary draft owns its target, text and validation. A previous edge error cannot attach to another selection. Width-drag Option owns a complete gesture; write-ratios is an independent preference. |
| `editor_data`, `editor_features/tex_table` | A TeX table index owns one immutable source and its exact document key. Unqueried/Selected(None or table ID) distinguishes an unqueried caret from a valid negative lookup. Same-target queries retain their model; rejected inner tables never fall back to an outer table. Source/owner changes drop the index; returning from another language resets selection before querying. Package metadata is an independent revision-owned cached result. |
| `handwriting` | Settled/Drawing/Queued demand and Idle/Running/Failed worker own generations separately; ink remains editable while older work drains. Stale success/failure cannot publish, and Undo to empty retires obsolete failure. |
| `app/tabs`, `tabs/motion` | Unassigned/Automatic/Pinned/Closed preview ownership preserves the automatic anchor and single-tab fallback. Closing the preview owner retires its render and selects the first surviving buildable tab, or leaves the source preview closed. Idle/Held drag and Settled/Sliding/Grabbed/Landing motion own gestures; editor and preview identity remain separate. |
| `app/workspace_switch` | Optional Pending owns destination, approved document keys and bounded departure continuation. Old-owned pages retire only after every approval/checkpoint completes. |
| `app/pdfium_state` | Render Idle/Requested/Received/Settled, search Unrequested/Queued/Requested/Ready/Failed and owned pending navigation compose independently. A failed decoder reopen settles only its own Find request and the same query can be retried explicitly. Exact resident coverage can settle a new viewport demand and cancel its obsolete raster without retiring search. A partial raster reply fills only missing pages and belongs to the complete demand key, including revision, scale and palette. Returning from search A to B to A cannot strand a request; reflow of a retained PDF cannot consume a new source's jump. |
| `app/version_history` | Independent inventory/comparison/backup/PDF workers own different tasks. Typed Choice and requested pair guard stale publication while old results remain visible. |
| completion/snippets/navigation | Tagged completion provenance and source-bound request/session/ranges own acceptance; a displayed item or caret observation is not a request in flight. |

## Git and external effects

| Owner | Explicit model and contract |
|---|---|
| `git::GitPanel` | Idle/Running owns workspace, foreground/background mode and job. Refresh demand can coexist with queued mutation; displayed diff is independent retained data. |
| `git/editor` | Shared Debounce owns refresh demand/deadline, replacing a second pending flag. Source-bound hunks still revalidate the baseline before mutation. |
| `github::CreatedRepository` | Requested/Confirmed(nonzero repository id) owns authoritative remote identity. Attaching returns the verified identity with local snapshot; no generic confirmed=true write. |
| `app/git_setup/github` | Idle/Preparing/WaitingForBrowser/DeviceCode/Cancelling owns sign-in state/code. Inspection labels derive from variants; late progress cannot revive cancelled work. |
| `app/git_setup` | Idle/Running owns operation request, job, cancellation and progress together. Retained uncertain-creation archive remains separate durable recovery data. |
| Git repository / GitHub CLI executors | Typed operations, reviewed snapshots, bounded synchronous processes and leases own effects. Existing durable creation intents prevent duplicate remote POST after uncertain acknowledgement. |

## Caches, queues and pure subsystems

Asset/thumbnail loads use latest-request ownership, token-bound results, stop
signals and RAII worker handles. Image ResidencyLease owns resident/evicted GPU
budget authority; visibility and accounting are independent facts.
GPU pipelines own Cold/Ready/Unavailable/Destroyed lifecycle; shared availability
is observed atomically rather than inferred from independent failure flags.
Tooltip focus owns Passive/FocusRequested/Focused/Dismissed intent separately
from the operating system's current focus observation. Screenshot
requests atomically move from queued to in-flight ownership and consume their
capture tokens once. Read-only desktop probes never authorize effects. Their
renderer view owns Idle/Pending(one-use RendererRequest) observation; retained
samples remain readable during a new observation. Native reload generations stay
separate from observation request identities, so old callbacks cannot publish or
retire a newer request. Wheel observations use a context incarnation and a
one-pass token, because a reopened viewport can reuse both its ID and frame
number. Bounded native routing and source-navigation traces are opt-in/test-only;
normal source navigation installs no diagnostic method wrappers.

Search compiled-query variants, revision-keyed editor/highlighter/folding caches,
workspace filtering, font/catalog caches and writing dictionaries keep valid
memoized products separate from pending IO. Negative cached lookups are valid
products. Parsing, UTF-16 mapping, auto-pairs, comment controls, math conversion,
color/font transforms and import analysis are synchronous transducers with local
stacks or typed results. Style flags, capabilities, filters, resolved preferences,
OS observations and profiling counters are not mutually exclusive phases.

## Verification record

Required Rust checks pass: formatting, strict Clippy for all default targets,
3,810 tests with 89 opt-in tests ignored, and 55 xtask tests with one ignored.
Strict Clippy also passes with both `desktop-ui-tests` and `profiling` enabled.
The full `profiling` test run passes 3,818 tests with 89 opt-in tests ignored.
The script suite passes 701 tests with one skipped; browser-controller tests
pass 421 cases. The earlier pinned real Tinymist full/partial edge probe passed 24
before the source-navigation anchor correction.
Native interaction evidence is tracked separately from these deterministic
checks and from framebuffer captures.
The [final check record](performance-results/state-machines-final-validation-2026-11-19.json)
retains the commands, counts and matching source identity before/after the runs.

Focused failing reproductions were retained before fixing unrelated
diagnostic/Liquid replies, duplicate index completion, discarded committed
Overleaf checkpoint receipts, stale
handwriting failure and successful null formatting. The exact display-math case
was checked with real Badness and Tectonic: ordinary multiline math and comment
spacing are valid; a blank paragraph inside `\[...\]` is not. Its misleading
endpoint cascade is replaced only when both exact diagnostics and a paired
paragraph break are verified against the provider snapshot.
Conditional TeX is deliberately left to the provider: skipped branches can
contain valid blank paragraphs, so they cannot justify this stronger explanation.

No new polling loops, background workers, idle filesystem reads or content logs
are introduced. Existing wakeups, bounded queues and passive deadlines remain
the performance contract. Preview JavaScript baseline/after operation counts are
retained in [the local measurement](performance-results/state-machines-preview-2026-11-18.json).
The [native scheduler component measurement](performance-results/state-machines-native-preview-2026-11-18.json)
also retains identical dispatch/replacement/completion counts before and after;
its component timings are not composed-window latency measurements.
The [tab-motion measurement](performance-results/state-tab-motion-2026-11-18.json)
retains identical positions, state size and transition counts; its small timing
difference is treated as noise. Formatting admission adds one relaxed atomic
increment per request, with no idle-frame work.
The [diagnostic-event component measurement](performance-results/tex-paragraph-normalization-2026-11-18.json)
records about 0.48 ms added for the verified cascade in a 95 KB source with 1,002
findings. Unrelated findings use the early exit; their timing difference is noise.
This is work on diagnostic publication, not per-frame or idle work.

Enclosing delimiter lookup derives its endpoint and interval indexes once per
document revision, then reuses them while the caret moves. The
[bounded-query record](performance-results/state-machines-delimiter-queries-2026-11-18.json)
covers both languages, long sibling lists, deep nesting and edit invalidation.
Persistent pair highlighting also reuses the editor's existing indexed cursor
coordinates; the
[coordinate measurement](performance-results/enclosing-pair-coordinates-2026-11-18.json)
checks equal geometry without repeatedly scanning all preceding rows. These are
component measurements, not whole-app rendering or idle-performance claims.
An edited revision still rebuilds each cache owner's index: Typst walks its
incrementally parsed AST, and the editor, input buffer and highlighter retain
their separate TeX caches. Warm-query reuse does not establish lower typing
latency.

Rename identity checks and spelling repair run only in the existing storage
worker, on changed owned paths or postcommit cleanup. They add bounded metadata
work, with no frame scanning, new worker, polling or idle IO. A successful physical
rename does not guarantee that Git stages its case change: the default
`core.ignorecase=true` can retain the previous index spelling even after
`git add --all`. Storage synchronization deliberately does not mutate the Git
index or configuration.
The [case-rename correctness record](performance-results/state-machines-case-renames-2026-11-18.json)
retains the actual filesystem probes, two failing-before data-loss cases, 108
passing real-module tests, source hashes and commands. It includes stored
spelling, inode, crash/reopen, local-edit, hard-link and no-follow checks; it is not
a speed or composed-window measurement.

The [staged-profile receipt record](performance-results/state-machines-staged-profile-receipts-2026-11-18.json)
reproduces a real completed refresh followed by a false “updated in another
window” conflict. The bound workspace now retains that commit independently of
the staged login browser. Follow-on queued work keeps the same physical owner;
wrong profiles, roots and epochs cannot claim its head or install source.

### Native interaction evidence

The focused TeX editing and intelligence journeys passed with real Badness:
successful no-edit formatting preserves source, and ordinary multiline/comment
spacing stays clean while blank and whitespace-only paragraphs get one accurate
Badness finding. Six fresh viewport PNGs were inspected under
`.tiptoptyp/screenshots/agent-review/state-machines-2026-11-18`; the message and
Problems row have no duplicate endpoint reports or clipping.

The extended TeX editing journey also passes command-math auto-closing,
environment completion, closer overtype, atomic deletion/undo, literal paste,
disabled completion and persistent innermost matching in both languages. Native
indentation and selection wrapping pass separately, including mixed space/tab
indentation and the document environment's existing body-indent rule. Fresh TeX
pairing frames and a release-build Typst interior-caret frame were inspected in
`.tiptoptyp/screenshots/agent-review/pairing-2026-11-18`: endpoint backgrounds have
no outlines, with correct text placement and clipping. The maintained 25-image
gallery was regenerated in one app session and passes `--validate-latest`.

Unchanged paths also passed native workspace departure, empty startup, background
preview, citation import, latexdiff generation/compilation/cancellation, TeX
documentation/magic, Git/GitHub setup, actual Liquid selection review/streaming,
foundation-model diagnostic review/apply/cancel, LTeX and partial zoom stress.
The initial Settings shortcut timeouts remain recorded; later controlled
background-preview and Liquid runs passed. Passive activation observation did not
establish a causal focus defect, so no speculative focus patch was applied.

The storage/account validation binary is `/private/tmp/ttt-complete-app` (SHA-256
`cae0aa61ed2c764750c004c026247d5811f9a2dee3a0c29652e62dc955205445`).
Its full standalone Overleaf workflow passes, including file creation,
duplication, cross-language rename, move/delete, isolated account staging,
original-profile Reset, reconnect merges, conflict review and cleanup
(`run-xugisgqc`). Workspace reopening, offline recovery and separate profile
lifecycle also pass (`run-fcl0k3wv`). The combined run passed Explorer, Overleaf,
Activity, indentation, Problems focus and preview find before its compact-table
wheel check failed (`run-nn4b7mbx`); that run is not a pass.

The same wheel failure was reproduced with bounded read-only diagnostics. In
`run-3fh9adi1`, both Typst table openings received wheel input and scrolled. The
first TeX opening received no new wheel at the native event boundary or in egui,
despite the driver posting the same plain-wheel configuration inside the focused
table window. The separate wheel trace budget was not exhausted. This establishes
a delivery gap before the grid, without identifying its cause; neither a table
patch nor an input retry is justified by that evidence. An explicit ordered
49-journey suffix on the diagnostic build
`/private/tmp/ttt-wheel-all-app` (SHA-256
`8d02fc96b8887eb6b714c9fae68adbeaab2e6398c2d212f9b6d89c9418d93755`)
passed arXiv tables, math grids, file versions and the command palette, then
stopped at a partial-preview source jump. It does not waive or count the failed
table check. The same build separately passes the complete TeX editing,
intelligence and saving journeys; its preview-scroll setup failed, and the
remaining TeX journeys were not run.
The [native input boundary review](performance-results/state-machines-native-wheel-boundary-2026-11-18.json)
retains the emitted/delivered distinction and the exhausted lifecycle-trace caveat.

The source jump exposed a competing resize owner. Exact methods extracted from
the pinned frontend reproduce a retained resize anchor cancelling a new smooth
source jump on the following cursor patch, both before and after the phase
refactor. An admitted current-renderer location now retires that anchor before
forwarding the original handler. Invalid or foreign locations cannot claim it.
The [source-navigation correctness record](performance-results/state-machines-preview-source-navigation-2026-11-19.json)
retains the before/after controls and regression coverage. On the rebuilt app,
the formerly failing partial forward/inverse jumps and detached inverse checks
pass. Full Tinymist still fails its forward jump despite healthy cache readiness;
that complete journey remains failed. The
[native validation record](performance-results/state-machines-native-validation-2026-11-18.json)
lists artifact identities, exact selections, successful subcases, failed runs and
fixture limitations separately. No complete aggregate pass is claimed.
The [direct full-mode diagnostic](performance-results/state-machines-full-navigation-diagnostic-2026-11-19.json)
also reproduces the failure on a real file opened through the normal CLI, without
a file chooser or prior backend transition. A valid positive smooth-scroll
request reaches the current scroll element; resize anchors are absent and the
two observed rescales show no net position change. The cause below that request
remains unresolved. The test-build trace does not justify naming a browser/host
defect or changing normal navigation behavior speculatively.

The [separate native zoom correctness record](performance-results/state-machines-native-zoom-correctness-2026-11-18.json)
passes 43 owned-view partial-renderer transitions (maximum anchor error 0.95 CSS
pixels). Full rendering passes responsiveness and one final vector request, but
fails the idle-refresh readiness precondition identically in frozen baseline and
current code; its transitions are not a pass. These owned-view checks do not
establish composed editor geometry. The desktop `partial_cache_edges` journey is
unavailable while macOS scroll-to-zoom owns global Ctrl-wheel; no zoom input was
posted and that system preference was preserved.

### Status feedback

`EditorApp::report_action` records an explicit command at its accepted effect
or completion boundary. A recent action owns the message, severity, and
expiry. Preview progress and other notices keep their existing bounded
history. A new action replaces the recent action. At expiry the bar shows
the latest status. A new error notice releases the previous message.
Typing and automatic preview navigation leave the action history unchanged.

Formatting requests carry their intent through source-key admission. The
math-conversion intent preserves the conversion message while its optional
formatter runs. Autofix edit requests carry the selected rule and prior
LTeX+ fix count so the admitted result can report both providers.

### TeX autofix scan

The TeX Quick Fix popup in `src/app/tex_quick_fix.rs` owns a popup generation,
tab and exact source revision. Refactor choices share the token-aware caret
checks from the editor menu. A Checking scan owns its cancellation signal and
worker until it publishes Ready findings. The panel displays enabled rules
that have edits on its snapshot. Closing the popup cancels the scan. A chosen
rule runs through ordinary autofix admission against the current preferences,
tool and source. A refactor opens the same guarded review as the editor menu.
Applicable refactors and rules show their configured shortcuts. The math
conversion page owns the same source-bound formula target used by the editor
menu and accepts only the conversion choices it displays. Back or Cancel
returns from that page to the main choices. Bracket conversion owns a
snapshot-bound list of sizing commands. It shares the math option keys and
returns to Quick Fix on Back when opened there. A direct menu or palette
invocation dismisses on Cancel. Cancel on the main page or the
opening shortcut dismisses the panel. An in-app selection returns focus to
the editor. Focus loss dismisses without requesting activation.

`src/app/autofix.rs::State` is Idle, Running(Task), Cancelling(Task), or
Failed(message). The task owns the exact document key and immutable source,
enabled rules, comment markers, tool resolution, cancellation handle, and one
result receiver. Its purpose is an editor action or a save carrying the exact
target tab, destination, save intent, formatter follow-up and close continuation.
Repeated shortcuts do not duplicate a running or draining scan. Editing,
document departure, closing, changed preferences, or a read-only owner cancels
admission. Cancelling retains the worker until its bounded subprocess exits;
late results cannot edit another source or retire a newer task. A successful
current result validates every original byte span and applies all selected
nonoverlapping fixes in one document edit/undo transaction. A no-op does not
change revision or undo history. Opt-in save preparation also supports parked
tabs; it edits only that tab and hands the corrected revision to the ordinary
durable-save lifecycle. The save payload's immutable `SaveIntent` selects the
manual-save or autosave preference both at admission and completion;
`ExplicitConfirmed` remains a manual save. Both preferences default off. Turning
off the owning trigger cancels preparation; changing only the other trigger
does not. Admission rechecks destination and Overleaf conflict guards before
editing. Formatter resaves bypass preparation to prevent loops.
A stale or cancelled save leaves the draft dirty; autosaves are rescheduled and
explicit saves report that another save is needed. Liquid's separate review
lifecycle is unchanged.
Activity exposes TeX autofix; desktop inspection reports idle/running/cancelling/
failed without source contents. Completion wakes only its owning viewport;
there is no polling repaint loop or idle disk work.

### Dialog keyboard ownership

`src/shortcuts.rs` resolves application, dialog, Quick Fix actions and conversion pages as
separate shortcut scopes. The Quick Fix pages can share keys because only one
page is active. Dialog and Quick Fix keys are routed by the active window and
leave editor input alone. A held dialog key cannot accept a later phase.
In Citation Import, Back returns from a result or proposal to its previous
step when no text field is focused. Accept uses the current enabled submit or
import action. Shift+Enter inserts a newline in the BibTeX editor. Text
composition owns its keystrokes until the IME commits them.

### Native tool window painting

Tool windows register deferred viewport callbacks. A document supplies a token
for UI-thread access to its current state. Editing fields, scrolling and hover
update the child viewport. Actions that edit a document, return its focus or
open a native picker run in its owner pass. Pending actions carry the document
key and the viewport generation. A source change or a retired viewport cannot
apply a stale action. Citation Import and LaTeXdiff retain a picker request
until the owner can provide its native parent. Worker completion invalidates
the tool displaying the result.

### TeX closer prefix input

`src/auto_pairs/provisional.rs::State` is Idle or Borrowing(CloserPrefix).
This editor interaction is separate from the syntax cache. Its payload owns
the exact document revision, stable tab ID, source/diff widget scope, validated
closing-token span and text, consumed byte/scalar prefix, and last painted
viewport frame. Equal document keys in different tabs cannot share provenance.

Only a committed typed backslash over a parser-matched closing command begins
borrowing. Matching characters advance the prefix and complete the closer
without changing source or Undo history. Divergent typing inserts its text and
restores the borrowed prefix before the original remainder; the caret stays
after the user's text. A batch that completes the closer and contains following
text completes first and processes the remainder normally. Backspace rewinds
the virtual overstep without deleting a closing command. Capacity failures
leave both source and borrowed state intact.

Ordered native input receipts retire provenance before manual navigation,
pointer/selection changes, modified deletion, paste, IME, cut and Undo. Moving
away and back within one frame does not revive it. Paste and IME insert literal
payloads at their current caret. Exact token/caret/revision checks fence every
continuation and rewind. The owning editor transaction can admit its resulting
revision only when its final token, caret and owner still agree.

Read-only, disabled and unfocused editors cancel ownership. Viewport paint
receipts also retire state when a source surface is hidden, replaced by another
panel, or stops painting; tab/document service departure cancels explicitly.
Desktop inspection exposes `auto_pair_phase` as idle/borrowing without token or
document contents. Idle checks inspect only the phase; active checks compare
the closing token, and input receipts are bounded by the current event batch.
This lifecycle adds no worker, timer, repaint loop or idle source scan.

### Effects samples in Settings

In `src/app/editor_particles/sample.rs` a click replaces the transient playback
for that control. An editor sample owns a private particle pool and feedback
envelope, with the selected action and preferences captured at the start.
Moving the sample, hiding it, changing its action or options, or reaching
expiry stops the playback. Reveal samples own only their start time. Only a
visible live sample requests another frame. No sample posts editor input,
changes preferences, or writes document or navigation history.

### TeX refactoring review

`src/app/tex_refactor.rs` owns the local transformation lifecycle as
`Closed | Naming(Draft) | Reviewing(Review) | Rejected { target, message } | Stale`.
Each live draft/review owns its stable tab, exact `DocumentKey`, immutable source
snapshot and original scalar cursor/selection. Opening a menu captures the
applicable operations for that target. The popup geometry and rows use that
same list while it is open. Invoking an action rechecks the owner and computes
its token-aware plan against current project inputs. Idle frames perform no
reference scan.

Inline-one and inline-all requests enter Reviewing or Rejected. For literal
preamble inputs, the project index bounds retained macro sources to 1 MiB.
Only declaration-only imports are expanded for analysis. The projected diff
belongs to the active file. Reviewing owns the exact imported sources used,
and Accept rechecks open buffers or disk, retiring changed inputs as Stale.
Unknown command arguments and package environments are opaque locally.

Extraction starts in Naming, where the draft owns an editable command definition and any validation
message. Select All, clipboard commands and Undo/Redo target the draft in its
focused child viewport. Its queued edit events retire with the draft. Make
argument edits only the draft. Preview expands every proposed call
and verifies the original TeX tokens, allowing only the requested braces
around individually matched, bare math script atoms.
A rejected definition retains the draft for correction. Preview
is admitted only in Naming and Accept only in Reviewing, so repeated or late UI
actions cannot retire another phase. Accept rechecks the exact owner, writable
source and full plan snapshot before one document edit/Undo transaction. Cancel
retires every payload and closes the owned native review viewport. Source edits,
owner departure and a failed ownership check enter Stale, which never revives
when old text is restored. Window teardown retires the review outright. Cancel
is absorbing within one native input batch, including a concurrent Accept.
The configurable Accept shortcut invokes the same review transition as the
Accept button. In Naming the same shortcut previews the definition or rename. Liquid and diagnostic reviews accept only a ready proposal,
version history requires exactly one restorable side for shortcut acceptance,
and an Overleaf conflict review requires an active manual merge.

Label generation reserves current source, project index and compiled label
keys before assigning the first available positive integer for each prefix.
Label generation and numbered-reference conversion use the same review.
Acceptance rechecks the project input, prefixes and compiler label values and
compares the newly planned result. Compiler numbers travel with the accepted
PDF. Actions can use those numbers only from a completed artifact at the
current preview revision with current TeX inputs, even if an older page remains
visible during a rebuild.

The editor retains admitted inline hints in `src/app/tex_inline_hints.rs`.
Project details advance with a completed source index and numbers advance with
an accepted compiler artifact. Pending or failed refreshes retain the last
values for unchanged commands. Source edits discard affected command anchors
and update surviving positions. The source widget maps those anchors onto the
exact buffer it lays out during typing and paints only the matching layout.
One weak layout handle covers the hint meshes built in the same pass. If the
viewport's font atlas or scale changes, the next frame lays out the retained
text again, even while the index or first PDF is pending. Bounded line
alignment also preserves exact command bytes across disjoint formatting edits.
Settings can retire individual hint kinds immediately. Replacing the source
or its preview owner discards the retained hints. The desktop inspector
reports visible numbers and details under `tex_number_hints` and
`tex_inline_hints` as fingerprints.

The complete Plan and Target stay intact while the displayed comparison trims
only unchanged outer lines around the first/last change. Review presentation
transitions from AwaitingFirstPaint to Presented; its first paint resets both
comparison scroll styles using the same bounded cache identities. Subsequent
user scrolling is preserved until the next review.

The `tex_refactor` desktop observation reports `phase`, `visible`, `current` and
only a draft fingerprint, validation-error presence and comparison
fingerprints/counts. The definition field's target reports its selection. The
review viewport is `tiptoptyp-tex-refactor` with framebuffer target `tex-refactor`.

A citation-key or label rename adds `ScanningRename` and `ReviewingRename`.
The cancellable scan owns the proposed key, active source revision, project
scope and open buffers. Its result records one original revision or disk
fingerprint for each project file. Acceptance rechecks every owner before
editing any source. Affected unopened files become dirty tabs with the
reviewed disk base and one undo transaction per file. Each tab saves through
the ordinary save workflow.

### Document window appearance

An explicit window theme takes precedence over its workspace theme. The
workspace choice falls back to the shared Appearance settings when cleared.
Workspace theme edits merge by normalized root in shared settings. A window
theme belongs to the window layout written at completed Quit and goes with
that layout when restored to another viewport.

The document owner resolves its palette and style on theme or font changes.
Document and tool callbacks select the owner's cached style as they paint on
the event loop. Immediate children restore the parent's appearance before
the parent continues painting. Native child theme commands are sent only on
appearance changes or when the native window is created.

### Undo history checkpoints

`core/src/editor_history.rs` stores text and caret checkpoints in a branching
tree. A checkpoint can share an immutable text anchor with other nodes and
encode just its changed span. The latest 200 edits keep their individual
checkpoints. Beyond that window, each doubling in edit age keeps one older
checkpoint. Compaction reconnects retained nodes through their closest
retained ancestors and carries the preferred Redo branch forward. A byte cap
can reduce retention for large rewrites. The root and current state remain
restorable.

`core/src/document.rs` owns Idle, Typing, and Composing edit runs. A typing
run can amend only its own latest checkpoint and requires the expected caret
and a gap of at most one second on the monotonic clock. An IME composition
keeps one checkpoint across its preedit and commit. Each source mutation still
publishes its own document revision. Caret moves, paste, commands, history
navigation, and document changes separate runs. A timestamp records the latest
source change in each entry. The widget supplies monotonic input time and the
document adapter supplies the timestamp when a mutation is recorded.
**Edit → Redo Alternate Branch** walks the other children in creation order.
Undo remembers the branch it just left.

Repeated Undo or Redo traverses the same edges and transfers the caret at
each step. The editor publishes the final source and caret once per input
batch. Native requests batch adjacent moves in the same direction, after
other input owners have had their turn. Explorer's Undo History draws nodes
and branches. The open panel reveals the active node on edits, navigation,
and layout changes. Node controls use stable sequences for focus. While a diff is
open, the tree derives its − Earlier and + Later markers from the review's
document key and checkpoint sequences. A single checkpoint selected on both
sides shows ±. Closing the review removes the markers. The outer ring still
identifies the active edit. Jump targets carry the document key and current
layout index. A jump chooses the destination
branch for future Redo, with one document update. A stale target leaves history
intact.

A successful local save may publish a private checkpoint through
`src/editor_history.rs`. Publication streams a bounded compressed archive after
checking that the same saved bytes still own the file. The reader in
`src/app/history_restore.rs` advances from Queued to Reading to Idle. A window
retains one reader and can replace its waiting ticket. Admission requires the
exact document key, file contents, representation and a valid bounded tree.
Existing JSON archives remain readable. A stale result leaves the active
buffer and its history intact.

### First PDF preview

`src/app/disk_preview.rs` checks for a same-name PDF when a saved source first
owns the visible preview. It moves from Idle to Reading to Checked. The result
can fill an empty preview for that source owner. A compiled artifact always
replaces the disk preview. The disk bytes carry no current build key or SyncTeX
map and cannot satisfy a pending export. The read runs alongside compilation.

### Quit and reopen document windows

`src/windowing/session_restore.rs` tracks Idle, Confirming, and Committed.
Quit from the menu or command palette enters the same process-close flow.
Confirming remembers the open window owners and their active tabs before any
dirty-file prompts change focus. Cancel returns to Idle and leaves the last
saved window layout intact. The shell consumes the native close receipt when
it admits Quit, so canceling preserves every open document window. Committed
captures each workspace and its on-disk
tabs after close confirmation and required background operations finish.
The shell writes only that committed layout to its existing persistence store.
Normal launch with no document or folder argument restores the windows, tab
order, selected file, and preview source. Managed Overleaf workspaces reopen
through their own persisted project sessions.

### Markdown builds

Markdown uses the Typst watcher in `src/compiler/typst.rs`. Its watch identity
includes the preamble and the source path. Each request passes the Markdown as
a string to `render-markdown(body)` in a private project mirror. Applying a
preamble change retires the active Markdown request, marks saved Markdown PDFs
stale, and schedules a new build when preview updates are enabled. The previous
PDF can remain on screen while the new build runs. It cannot satisfy an export.
Generated Typst diagnostics appear in Problems without pointing into the Markdown
source.

### Typst watcher and PDF output

The Typst watch adapter moves from AwaitingStart through Compiling and Settling
to Idle. A start owns the revision, timer, and diagnostics. A duplicate terminal
record cannot settle a second request or overwrite a completed result. A new
start discards the earlier settling result. Where the filesystem supports
watching the private mirror, only a settled process can reuse it for a later
revision. Same-revision requests and superseded in-flight builds get a fresh
process and output path.

PDF publication in `src/app/pdf_actions.rs` and `src/app/build.rs` waits for its
source's compiler or opened-PDF asset. An opened PDF export joins the active
read or starts a new read, including a retry after an earlier read failed.
Only a successful read for the active asset can satisfy that wait. A read
failure or disabling TeX builds retires the matching request and records the
failure for its source, allowing a retry. Changing the Typst command retires
its worker before polling results while retaining the previous preview pixels.
When live builds are paused, a failed manual build releases the compiler the
same way as a successful write.

Printing in `src/app/pdf_print.rs` opens the system sheet using the selected
PDF bytes. An unmaterialized source PDF queues a private compiler build.
The request waits for its exact source tab, document lifetime and revision,
and rejects a preceding compiler generation. An open PDF instead waits for
the active asset's bytes. Source changes and load or build failures retire
the pending request. Printing never updates the adjacent PDF or its saved
output receipt.

### Local formatting and BibTeX diagnostics

`src/app/local_formatting.rs` runs queued BibTeX and TeX code-block formatting
in a finite worker. Completion requires the original document key, request
token and effective formatter settings. It applies the common protected
formatting transaction and cursor mapping. On an admitted reply, the
transaction reads the live caret and selection so navigation during formatting
survives. Strict LSP edit validation precedes formatting-specific text anchor
mapping in `core/src/text/formatting.rs`. The mapper follows both scalar
endpoints through whitespace changes and preserves nearby unchanged lines
when replacement text changes. It runs once on a reply, including format-on-save
and embedded TeX, with no per-frame work. `src/app/bibliography.rs` debounces
syntax diagnostics by document revision. A completed worker can publish only
for the active bibliography and current lint setting.

### Tectonic builds and Biber recovery

`src/compiler/tex.rs` admits each finite build as `Admitted` and emits its start
events on entry to `Running`. A Tectonic request starts in `Converging` or
`Seeded`. The seeded phase owns its staged auxiliary inputs in the private
source mirror. Tectonic still decides whether to rerun TeX. A successful seeded
attempt must regenerate each staged input. On failure or incomplete auxiliary
output, the phase removes the staged paths and starts one clean attempt in a
fresh output directory with the original request and deadline. A project-owned
file at a seed path bypasses staging.

When both kinds of retained output exist, `VerifyingBibliography` tries one TeX
pass. A bounded probe that finds changed local bibliography bytes sends the
request directly to `Converging`. The replay launcher still owns the exact
generated control file and resolved data check. `VerifyingBibliography` admits
the PDF only after the launcher confirms Biber reuse and the
complete generated auxiliary state matches the prior build. A changed or
unverified Biber input sends the request through the normal build before
starting Biber. When an eligible preamble has been compiled, this pass uses
the retained format. The format skips the exact
original preamble lines, keeping the source intact for named reads and
SyncTeX. A failed pass, changed bundle, missing resource, or unverified
bibliography follows the ordinary fallback. The first edit after an idle
TeX preview starts immediately.
Further edits while a preview is pending still debounce and supersede work.
A same-path TeX autosave keeps a queued build or the live build's matching
source snapshots. A save without that ownership proof can schedule a rebuild,
including a saved bibliography file.

`src/compiler/tex/biber.rs` records the control and data files Tectonic hands to
Biber, along with the resulting bibliography and diagnostics. The Unix launcher
can report `Reused`, `Completed`, or `Unavailable`. Reuse requires the same
literal invocation, exact control bytes and every declared local data file's
bytes, checked inside Tectonic's external-tool directory. The control file
includes citations, citation order, resource declarations, sorting and source
maps. Unsupported data sources and Biber configurations run Biber normally.
Activity records when the bibliography output was reused.

`src/compiler/tex/preamble.rs` owns a tab's `Preparing`, `Ready`, or
`Rejected` format. A successful build with verified auxiliary and Biber output
can prepare a bounded format in the tab's private workspace. Exact prefix
text, bundle identity, the staged BibLaTeX bytes, and the tab's existing
compiler key scope reuse. Standard class and package declarations qualify.
A project-owned preamble override, custom format, or unrecognized prefix
uses the ordinary build. Activity records when a verified PDF used a compiled
preamble.

For an eligible fast pass, the Biber job can start Kpathsea's configuration
lookup in an empty sibling of the external-tool directory. Flat bibliography
inputs and a matching parent qualify the launcher to use that lookup. The
current request owns the subprocess and verifies its result before publishing
a PDF. Other working directories and custom TeX search environments use the
ordinary lookup at invocation. The compiled format retains one executable
replay launcher. Each invocation still gets its own seed inputs and proof of
reuse.

On macOS, a universal Biber that exits 255 while extracting its architecture
with lipo gets one native invocation from the same binary. This happens inside
the owned build or cache query. Its private directory owns the extracted file.
The original installation still identifies the matching BibLaTeX package and
the document cache. Other exit reasons pass through unchanged.

On a Biber protocol mismatch, Tectonic can retry once with the matching BibLaTeX
package from the selected Biber installation. The retained document owns a
validated private package snapshot. Unix build mirrors can link its read-only
files without linking the original TeX installation. An interrupted extraction can
take one fresh runtime-cache attempt, including after failure of a previously
reused runtime. Each retry retains the engine, request identity and deadline.
Only a current successful PDF replaces the tab's retained results.

`src/compiler.rs` parks the retained results on pause or preview switch and
reactivates them for the same live tab. The resolved root, entry, command and
executable identities scope reuse. A cache reset invalidates the retained
Biber runtime and output. Superseded results cannot update the preview or the
retained state. Format preparation may finish for a parked live tab. Closing
the tab wakes the worker to terminate its preparation and release its retained
results even while idle.

### Command Palette selection

The palette popup captures its input origin and the active source tab and
revision when it opens. Contextual editor entries derive their target and
availability from that snapshot once. Search can still return names of
unavailable commands and explain how to enable them. Dismissal drops captured
targets. Selection transfers the exact target to the pending popup action, where
the tab and revision must still match before the ordinary editor dispatcher
can run it. TeX autofix selection also rechecks the specific rule, tool
availability and worker state before it starts.

Workspace selections also retain the exact Explorer row and workspace identity.
Execution checks the current selection and resolves it again against the
workspace tree before forwarding to the existing Explorer action. Selecting
Quit forwards a request to the same process-level close flow as the native
Quit menu.

### Status history selection

An operation identifies success, progress, caution or failure when sending
a status message. The view never infers failure from a file name or a
translated message. History coalesces identical consecutive text with the
same error flag. A change to that flag creates a new entry.
Compiling and rendered notices carry the document key. A ready caption
requires an accepted render. A Tinymist receipt matches the server token,
page generation and retained edition. A PDFium receipt matches the retained
artifact and its build inputs. Editing a chapter can therefore invalidate a
pinned preview even with the main file unchanged. An older zoom texture or a
server connection cannot establish readiness. A manual refresh can admit a
new edition while automatic updates stay paused. Closing the last local
tab returns to the workspace notice. The CLI reports the history text in
`chrome.status`, the caption in `chrome.caption` and its icon state in
`chrome.mark`.

The floating overlay has a bounded line count and independent hold and fade
times. `NoticePhase` is quiet, timed with an exact wake ticket, or holding
the visible stack. Hover freezes just those rows at the configured opacity
cap. The whole stack, including the gaps and the path to its first line,
shares one stationary dismiss target. Leaving restarts the visible rows.
New messages, a change in available space and focus loss release the hold.
Dismiss retires even offscreen floating timestamps while preserving the
current notice and the history log. Late ticks cannot revive a held or
dismissed stack. No frames are scheduled after expiry.

Blood reserves space for the measured document readout, retaining position
and selection ahead of totals on narrow windows. The last measurement is
keyed by the displayed string, host, face, size and font generation.
Floating history starts at the same text origin as the footer at every
scale, including in Vim mode. It fits in the bottom third of the document,
clear of Find, the bottom panel and a moved preview toolbar. Measured label
widths bound hover. Sidebar ink underneath fades only at paint time, so a
parked frame retains its full colors and the window keeps its transparency.
A short pane hides older notices and cancels their
wake-up without deleting history. Restoring space checks the original
timestamps.

Opening status history captures the bounded log for that popup. The popup
owns selection, initial row focus, and scrolling, so a background notice
cannot change which message the user is reading or copying. Copy uses the
full text of the selected entry. Escape and explicit close return focus to
the owner window. Closing on blur releases the snapshot and leaves focus
where the user moved it. Reopening takes a fresh snapshot.

### Vim source editing

Vim is opt-in in `AppSettings`. The source editor owns a modal interpreter
(`src/app/vim.rs`) bound to the active tab by `src/app/vim_editor.rs`.
Normal, Insert, Replace, and Visual phases carry their own transient input,
replacement history, or selection. Counts, operators, and remap prefixes
are canceled on ownership changes. The unnamed register can outlive a tab
switch, while cursor and motion state are retired with that tab. A modal
selection tracks its document revision and widget endpoints so an external
selection or edit cannot reuse the old Visual range. Vimlet resolves standard
motions and text objects against the borrowed source. The adapter converts
Vimlet byte coordinates to editor scalar positions and keeps indexed vertical
movement in tiptoptyp.

The adapter admits input only to the focused live source editor. Stock
Insert typing retains the same TextEdit, IME, and auto-pair path. If a modal
command follows an admitted native edit in the same event batch, the
adapter defers that command until TextEdit has published its new cursor.
Modal writes use the normal document transaction and undo history.
The command line holds keyboard focus only while it is open. Escape closes
it, and Return dispatches within the active document. There is no recurring
timer. An unfinished remap schedules one expiration repaint.

The workbench accepts a separate window chord while an Explorer section,
preview canvas, or bottom tab owns the keyboard. Its prefix belongs to that
panel and focused widget and expires on the next input after three seconds.
Moving focus retires source commands still queued for the old owner.
Explorer header and search focus are competing one-shot requests. Preview
focus belongs to the visible source or the selected asset document.

### Local save conflict

A guarded write returns the exact conflicting disk snapshot. An explicit
save opens the review when the submitting document and revision still own
the result. Automatic saves report the conflict in the status bar. Review
preparation runs off the UI thread and uses the last saved source as the
merge base. The comparison retains the disk and editor versions while the
merge draft is edited.

Keeping the editor or saving the merge submits a save with the reviewed
disk fingerprint. Choosing the disk version rereads it before adoption.
A newer observation replaces the comparison. The reviewed document,
revision, destination and continuation must still match for any choice.
Adopting the disk version leaves a clean editor and can release the
original close or open continuation without a write receipt.

### Viewport text layout lifetime

`src/viewport_fonts.rs` registers one egui plugin per context. The shared atlas
in `vendor/epaint/src/text/fonts.rs` owns one current cache and dormant caches
only for live native viewports. On each pass Fonts finishes the preceding
generation, then the plugin selects the incoming viewport before widget layout.
Child animations cannot advance the source cache's generation. The next pass
drops departed viewport IDs, atlas replacement drops all layouts, and admission
of the parked source image clears its viewport cache immediately. The hidden
root keeps its ID and clears its layouts when the document closes. These
transitions add no wakeups. The viewport font and editor frame tests exercise
interleaved paints, closing, parking, incremental edits and atlas replacement.

The source editor uses one weak layout handle per active row index. Reuse
requires the same immutable syntax output, wrap width, search results,
selected range, highlight colors and inline hints. The current viewport
also verifies cache membership, exact galley identity and display scale.
A miss runs the normal layout path. A hit keeps the paragraph entries live
for the next edit. Folding applies after reuse, including any new fold state.

### Preview reading

Each window moves from editing to waiting when it shows only the preview. The
one-hour deadline belongs to a specific source revision, target tab and preview
backend. In reading mode the PDF remains available while editor services,
indexing and workspace watches are parked. A source jump, target change or
leaving that layout resumes the watches and checks disk state. A live Tinymist
preview retains its server so scrolling and source mapping still work.

### Folder identity

An open workspace and each open document directory have a filesystem identity.
Existing watcher notifications and verification events check for a changed
location. macOS bookmarks resolve without UI or volume mounting. A confirmed
move rebinds tab paths, preview ownership and history in one action. A missing
or ambiguous directory stays unresolved. Active saves and pending document
transitions prevent rebinding. Closing windows publish recent workspaces before
the shell releases them. Restore resolves bookmarks before testing paths.

### Preview link hover

In `src/app/pdf_link_preview.rs`, a hit belongs to one PDF revision, page and
link rectangle. Leaving before the configured delay cancels `Waiting`.
An `Open` card accepts the pointer from the link and retains it during a drag.
Wheel and drag events inside the viewer change its own view of the destination.
Leaving, scrolling the main document, Escape, focus loss or a change of PDF or
palette releases the card. A web address is literal text.

In `pdf_link_viewer.rs`, the initial view spans the page width. Double-click
restores it. A resident texture remains visible if a higher resolution is
needed. Each card can request one bounded raster in the current palette.
Only the owning card can accept the result. The desktop test observes the
visible page rectangle in `pdfium_render.link_window`. Tinymist uses a separate
SVG view of the page in `src/preview_navigation.js` and request tokens to reject
late file contents.

A heading click navigates independently of the original link. PDFium resolves
TeX names from the open PDF's destination handles. A unique auxiliary-file
anchor identifies a label. A citation destination identifies a key whose
current bibliography location is checked again on click. Printed numbers
alone never identify a TeX source location.

### Repeated history navigation

Ordinary navigation applies its first change immediately. Another history move
from the same revision within 125 ms starts a repeat run. The editor restores
every destination and keeps a visible caret in place. Quiet, focus changes and
unrelated input end the run. Only the current owner may publish the final
revision to preview and language workers. The layout cache can reuse individual
paragraphs across revisions after checking text, display scale, wrap, styling
and every overlapping section. No extra document snapshots survive eviction.

## Blood desktop implementation

The [Blood package](../blood/README.md) has its own event loop. A native event
names the owning window and document. Closing a window unregisters it before
teardown. Late native events for that window cannot reach a replacement.

| Owner | Transition and admission |
| --- | --- |
| `window.blood`, `document.blood` | A window mints never-reused document identities. Revisions increase on edits and history navigation. Undo branches hold byte-range patches with both selections. Dirty state compares the current text with the saved snapshot. A pinned preview refers to an owner, independent of the active tab. |
| `files.blood`, `native/files.m` | A synchronous coordinated save admits one exact document key. It stages bytes beside the target and compares the disk baseline before exchanging files. Conflict, precommit failure, committed and durability-uncertain outcomes have separate close behavior. Cancelled close approval leaves the batch open. |
| `build.blood`, `preview.blood` | A delayed preview ticket and live compiler job are supersedable. An explicit PDF job has its own token and destination. Completion consumes only its exact token, checks the revision and validates the PDF. Failed refreshes retain the prior artifact. |
| `native/process.m`, `native/pdf.m` | Each process belongs to its window and token. Cancellation revokes delivery immediately. The launch worker retains the child through exit, including when its token has been retired. Final window teardown gives all outstanding launches one shared 1.2 s deadline so the 600 ms termination fallback can run. File switches and other window closures do not wait for this group. PDFium serializes raster work. Visible page demand is bounded, one render is active per surface, and a scale or palette change revokes acceptance of old pixels. |
| `language.blood`, `protocol.blood`, `intelligence.blood` | Each server has a separate transport token, initialization and preview requests, and bounded cancellable document requests. Only the current token and expected phase can advance startup. Replacement or departure closes the old URI and revokes its requests. Only matching revisions and selections may apply edits or navigation. A timeout removes only its own request. |
| `find.blood` | Query, options and replacement invalidate the snapshot. Ordered UTF-16 matches become UTF-8 patches in one pass. Replace requires the same document and revision. One replacement requires the selected match. An invalid pattern, timeout or partial result never applies a prefix. |
| `storage.blood`, `main.blood` | A private profile retains the original RON map and JSON keys. Preflight opens a bounded regular file once. Invalid preferences stop startup before any write. Shared settings are validated before publication to the other windows. Session restore uses the last confirmed quit and is skipped for an explicit path or capture. A conflicting instance cannot overwrite the saved baseline. |
| `projects.blood` | A save ticket belongs to one document and revision and is consumed once. Each tab has an independent delay. Changing the workspace asks about all dirty documents before cancelling work and departing. A repeated choice of the current folder keeps its tabs, preview and selection. |
| `decoration.blood`, `themes.blood` | A scroll, revision or theme change replaces the style timer. Its owner must still be active when the timer fires. The pass reads the current viewport and revision and works in UTF-8 until the final native ranges. Temporary styles leave source, history and IME marked text intact. A window override survives shared theme changes until reset or workspace departure. |
| `shell.blood`, `screen.blood`, `dialog.blood` | Each document window owns one focus, sidebar filter, expanded sections and pending input queue. A modal stage temporarily owns private input. Closing it returns control to the originating window before deferred events are admitted. Settings has a separate stage and focus. |
| `live_pages.blood`, `native/navigation.m` | A Tinymist token owns a private output folder and loopback channel. Each open, change or departure of a synced document advances a generation. Idle, Delayed and Exporting keep at most one render request. Pause cancels the request. Only an exact request, generation, preview key and server can replace the retained pages. Late or duplicate messages leave new work alone. A reverse jump checks the displayed edition. Disconnecting or replacing a server retires its channel. |
| `macro_scan.blood`, `macro_dialog.blood`, `macro_template.blood`, `macro_inline.blood` | The definition dialog owns a scratch declaration and field selection. Each parameter replaces selected tokens in that draft. Preview revalidates the original document key and selection, parses the draft, then transfers one plan to review. Cancel at either stage leaves the source unchanged. Inline actions use the same review path. |
| `review.blood`, `label_index.blood`, `labels.blood` | Quick Fix belongs to the source revision and original selection. The synchronous review window owns its proposed source, diff, cursor and scroll state. Cancellation discards it. Apply checks the project inputs and owner again, then updates the document and selection in one history entry. Label edits read included buffers without editing those files. |
| `synctex.blood` | A source jump waits for a matching TeX edition when the build is in flight. A page click carries the displayed PDF identity. A running search owns one token, PDF path, source revisions, current tab and selection. A later request, navigation, edit or project exit retires the search. Only a matching result can change page or open a project source inside the private mirror. |
| `build_inputs.blood`, `tex_magic.blood` | A compiler job owns the main revision, project root, compiler preferences generation and ordered edited-tab revisions. TeX resolves a bounded chain through open buffers before disk. The worker stages unsaved files privately. Both export and preview compare the captured inputs again before replacing output. Changing a dependency, reverting or closing a revised tab, or changing compiler settings invalidates the result. |
| `printing.blood` | Print is idle or compiling a private PDF for one token and source revision. Escape or project departure cancels preparation. Only the active token and displayed inputs may hand off an immutable PDF to the owning Blood window. The macOS sheet owns its bytes after handoff and rejects another sheet on that parent. Cancellation and submission then belong to the system. Offscreen sessions allow only a file copy. |
| `paper.blood`, `native/pdf.m` | The page surface keeps a bounded set of textures, pending raster tokens and navigation history. Replacement retires the old archive. Each accepted raster needs a matching pending token. A CLI wait completes after its edition paints. |
| `folding.blood` | A collapsed Typst region maps UTF-8 source to a visible ellipsis. Edits in projected text map back to complete source ranges. A one-key deletion at a marker only opens it. Source navigation opens hidden targets. History navigation drops folds. |
| `snippet_fields.blood`, `snippets.blood` | A snippet insertion and its supplementary completion edits share one validated history transaction. Only a numbered field belonging to the current document key can advance or mirror an edit. A successful update rebases every following field and advances the key. Escape, history, a conflicting edit or the final stop releases the session. |
| `window_style.blood` | Blood UI draws one background tint and optional gradient. The editor and matching Comfy paper share a tint layer. The rail shade and opposite-polarity page colors are independent. A visible stage updates glass with the active palette. Headless captures retain the framebuffer alpha. |
| `settings_form.blood`, `library.blood` | Each Settings window belongs to one host. Search and scroll stay local. A field sends its stable name and proposed value to Blood, which validates a copy of current shared preferences before installing it. Library editors own drafts until Save. Cancelling or previewing a draft cannot publish it. Delimiter conversion requires identical expanded text and ranges. |

### Blood modal input

The active source owner holds Normal, Insert, Replace or Visual mode. Visual
mode owns the anchor, head and line selection flag. An operator, motion,
count and command prompt are cleared when focus changes to another document.
The unnamed register, last search and repeat sequence survive tab switches.
Insert and Replace close their undo group on Escape or owner departure.

A pending mapping prefix holds its ticket, original key sequence, document
revision and selection. The window timer is replaced on each accepted prefix.
Only its current ticket can drain the pending input, and a changed document
or selection discards it. The native panel prefix additionally checks the
first responder. It is cleared on pointer input and cannot outlive a move to
another pane. View focus and panel selection stay independent of Vim mode.

### Blood file chooser and form input

Open, Open File, Choose Folder and Save As have separate file intents.
Each chooser owns a directory listing, a generation for row presses and
either an editable path or a selected entry. Returning to a parent
invalidates the previous listing. Only directories are eligible in
Choose Folder. Save As keeps the filename while navigating and leaves
replacement authorization to the owning save or export operation.

A dialog field owns its text, history and preedit. Switching fields
cancels the previous mark. Native and driven pointers use the same
press and release code. A drag belongs to a particular field and
document revision. Resizing, resigning focus and keyboard navigation
clear a held press. A dropdown gets first refusal over its parent.

### Blood CLI sessions

Only an explicit drive launch reads standard input. A command occupies the
single reply slot until delivered. While a modal form owns the responder,
the same input channel controls that form. A preview or export wait holds
the exact document key, operation and timer ticket. Preview follows the
visible surface, including asset tabs. Export follows the manuscript used
by Save PDF or the standalone PDF when there is no source. A document
preview wait checks the source revision, accepted build inputs or Tinymist
edition, and the current paint. The renderer identifier and generation
must agree with the retained edition. Earlier textures can remain visible
while a replacement is pending. A paused wait can observe a one-time
refresh through font discovery, server startup and paint. A stale idle
preview fails without launching work or enabling automatic updates.
Timeout revokes only that ticket. Closing a window cancels
timers, jobs and its private scratch space. The session never takes control
of an existing window in a different process.
### Blood terminal and Metal surfaces

A window allocates a pane ID when it opens a shell. A linear session owns the
PTY until EOF, replacement or window departure. Read and write readiness each
park after one notification. Blood matches window and pane ID, drains up to
four read buffers and rearms the descriptor. Pending writes use BTerm's
bounded queue. EOF retires the PTY but retains the last grid, search state
and selection. Refresh installs a new ID only after successful startup.

The active visible pane alone schedules a Metal presentation. Input and PTY
output share one pending frame. Search, resize and scrollback maintenance
use the next deadline from the pane. Hiding the panel cancels presentation.
Removing a pane cancels its deadline. The desktop consumes all remaining
linear processes before shutdown. Screenshots use a fixed transcript without
a shell. A CLI terminal wait owns one pane ID, substring and timer ticket.
### Blood UI controls

A stage owns a Blood UI scene, window and presented controls. The source,
sidebars, document textures, overlays and action bars share its coordinate
system. A size or model change replaces the bar revision. Live pointer events
and CLI input both use the presented hit regions. Cancelling a press or
reordering a tab clears capture. Reordering preserves the active buffer and
preview owner. Closing the window releases its Metal surfaces.

### Blood repositories and comparisons

`Repository` has one of three phases. Idle owns no process. Reading owns
a window-local ticket, workspace, tab owner and path. Writing owns a
repository ticket, operation, optional patch directory and a request to
refresh after the write. Tab changes cancel a read. A write completes in
its original repository and holds workspace departure until the worker
returns. A tab switch during a write retires the old markers immediately.
Only the matching job consumes the receipt. Pending commit text, the last
status report, the fixed comparison baseline and the current document
revision are retained independently.

When the workspace lives below a private `.tiptoptyp` directory, the Git
worker and new terminal sessions stop repository discovery at that
directory. The worker also checks the resolved root before reading status
or comparing a write request. The Preview Playground thus starts without a
repository even inside a checkout. Switching to the separate Heat equation
example discovers its own repository and local origin as usual.

The window owns the inline Git message field and its edit history.
Escape, collapsing Git and losing focus retain the draft. A workspace
or repository identity change discards it. The focused field can borrow
vertical space without overwriting manual dividers. A status read for
the same target lets the commit command refocus an available draft
immediately. The submission button derives its scope from the accepted
review. A status read, an active write or marked text disables submission.
The workspace checks the review generation and rejects unsaved files.
A commit write carries that generation
and the draft revision through the worker. Only a successful receipt for
that pair can clear the draft. A newer edit, failed write or refresh keeps it.

An enabled assistant starts once on local focus of an empty Git field.
The window owns the request number, field revision and read-only proposal.
A stable review ID changes only when the accepted repository snapshot
changes. It is independent of the status generation that guards submission.
The workspace pairs those IDs with the document owner and provider.
A one-shot delay, read-only Git worker, inference and final Git check each
have a different cancellation token. Only the pending event type and token
can advance that step. Both reads require the exact reviewed repository.
The model sees only the bounded staged excerpts and relative names or a
names-only summary. Typing, preedit, Stop, another review, changing providers
and owner departure retire pending work. A repeated or late completion
cannot repopulate the field. The preview and real field have distinct
scroll targets. Tab or Use inserts one undoable edit. Only the normal
submit route can write Git. See `blood/tests/ai_commit.py`.

The worker locks the repository directory for writes, then compares the
reviewed root and identity, branch, commit, staged object IDs, worktree
file stamps, author and origin with a fresh scan. Hunk staging rechecks
both Git texts and applies a patch to the index. Reverting a hunk edits
the current document through normal history. Reverting saved files
requires reviewing the full list and preserves staged changes. Unsaved
buffers survive any external reload.

In the ordinary editor, the Git gutter and overview share one projection
from source hunks to visual row intervals. A new marker generation, text,
fold projection, wrapping or viewport size replaces that layout. Scrolling
reuses the intervals and clips their painted and clickable portions below
the sticky rows. The overview uses the native knob travel, including its
minimum size. Indistinguishable neighboring marks share at most one target
per change kind per point. Gutter and overview presses bind the displayed
generation. A new generation, owner or revision invalidates the release.
The left strip opens a review and the right marks move the caret.

When the bounded whole-file diff returns a single coarse replacement,
Git review looks for two consecutive matching lines to resume alignment.
It limits each gap search to 32 lines, charges candidate comparisons to
a four-million-byte budget and retains at most 2,048 hunks. Unresolved
text stays together. The original byte ranges and independent index
precondition still govern staging.

An inline review owns a document revision, marker generation, hunk index
and one ticket. Stepping replaces the ticket. Deactivation, a new revision
or an outside press retires the surface. A stale release cannot answer the
new review. Hunk writes can supersede a status read. A write in progress
rejects a second write. The worker still verifies the reviewed index.

Full comparison retains the original HEAD text and, in MiTeX mode, a
checked display projection. A newer HEAD requires reopening before staging.
Edits compare immediately in full view and debounce in normal view. Wraps
and change ranges own the paired rows. Scrolling reuses them. Original
selection and copy have their own focus. Leaving comparison restores the
regular rows and outer editor divider. A disk comparison retires Git
ownership. A CLI wait tracks both the workspace and the tab.

A translated Intel worker can encounter Apple developer tools with only
an ARM slice. If the first Git on PATH is the system launcher, a worker
under Rosetta asks macOS to start that launcher as ARM. The repository
commands and Overleaf ignore checks share this choice. Other installations
keep their own executable selection. The worker chooses the architecture
before any operation, so a failed write never triggers a second attempt.

### GitHub setup in Blood

A Git worker can also own one hosting operation. Checking, sign-in, waiting
with a device code, creation, connection retry and clearing a missing request
use that worker’s ticket. Only sign-in admits a device code. Cancelling
removes the ticket and code, terminates the worker and schedules a fresh
repository read. Account details and recovery receipts outlive transient
worker actions. The per-profile lock serializes sign-in and creation.

The helper, profile and receipts live under the Blood app’s private support
folder. A pinned manifest authenticates the helper download and executable.
The worker accepts one active personal account backed by the keychain. An
unexpected on-disk token fallback removes the app-owned profile file and
stops the attempt. The UI receives no credential material.

Before creating an empty repository, the worker confirms account, local
repository and name availability. A durable receipt records the request
before POST. A verified response adds the numeric repository ID. A retry
performs GET and checks owner ID, repository ID when known, name, visibility
and canonical URLs. Only that confirmed repository can be connected. The
receipt is removed after connection, or after the user explicitly clears a
missing request and a new lookup confirms absence. Restart and cancellation
keep uncertain requests recoverable.

### Blood table drafts

A document owns at most one table ticket. It records the opening revision,
owner, source range and exact original slice. While the child holds that
ticket, the editor accepts navigation, copy, search and background results.
It holds tab changes and other edits until the draft leaves. Resizing and
scrolling affect only the child. Apply validates the draft and the original
slice before replacing the table and adding any required TeX imports in a
single undo step. A missing preamble leaves the draft open.

Literal cells and compiler samples are separate. A sampling job owns its
token, temporary project, log and target cells. The opening ticket and
revision must still match before its result updates locked cells. Apply,
Cancel and owner departure retire the job. A late or repeated result
cannot populate another window. Failed samples leave expressions locked.

`TableTools` lets the workbench show either the format controls or the
removal controls. Closing them retains the formatting scope. Each open
dropdown carries the draft ticket and one `TableFormat`. Only a matching
ticket, a cell target and a listed preset can change the grid. Dismissal,
resize and blur clear any held menu row. Selection belongs to a
`TableEditKey` with the draft target and cell slot. A field press never
activates the cell again on release. Only the Apply variant of
`TableResolution` carries a source replacement.

### Blood source input and decoration

The document owns canonical UTF-8 text, the revision and the folded ranges.
The editor owns the visible UTF-16 selection, marked text and a bounded
syntax view. Edits replace that view before the first new draw. Scrolling
recomputes it when the visible rows change. Diagnostics and snippet fields
are a separate layer. Each requires a matching document key and maps through
the current projection before it can be drawn. Composition updates the
candidate location. Only a commit edits the document.

The editor indexes sticky scopes by projected byte offset and language.
An ordinary one-line prose edit can shift offsets after a verified common
prefix and suffix. A structural edit, changed embedded ranges, a language
switch or another owner requires a fresh index. Layout maps the enclosing
scopes to wrapped rows and UTF-16 jump targets. Headers sharing an end
move together beneath their parents. Only their visible rectangles accept
input. Scrolling, replacing the text or leaving a window cancels a press.
Revealing a selection leaves room for the pinned lines above it.

Typst headings share a lexical rule across the local Contents list, project
directory, highlighting, folds and sticky scopes. A leading equals sign
inside math continues the equation. It cannot replace the enclosing
heading or displace a Git mark. When a delimiter may span lines, the
local list verifies its heading candidates through the last candidate
line. The project index can then replace that list without inventing a
temporary section.

Typing a backslash over a TeX math or environment closer records a provisional
step with the owner, revision, full closer and current caret. Each matching
character advances that step without history. A different character starts
a new command immediately before the original closer. Backspace rewinds
the step. Selection changes, paste, an edit, leaving the tab and losing
focus retire the step. Returning to the same byte position cannot revive it.
### Blood formatting

A format request belongs to the active document and its revision. It either
waits for the selected server to initialize, owns a request on that server,
or owns a tex-fmt process with an optional example range. Edits, switching
tabs, opening a table, settings changes and replacement requests retire that
owner. The first matching reply consumes it. Invalid UTF-8, empty output
for nonempty source, invalid ranges and mismatched marker boundaries leave
the source unchanged. The CLI exposes completion through `wait format`.

Manual save writes the user's version immediately. Only a successful result
for the same revision can trigger the second save, which checks disk identity
again. Formatting commits a single undo step, keeping both selection endpoints
anchored to the surviving text. Autosave and Save All bypass this request.
### Blood diagnostics

Each provider publishes a replacement set for one open document. An explicit
server version must match the document revision. Unversioned messages use
the revision most recently sent to that server. The Problems panel retains
the previous set while the buffer changes and marks it as updating.
Only current results can navigate the source. Each result owns a
unique selection ID, so replacing a row at the same index cannot retarget a
queued click. Closing a document drops its results. Stopping a provider
retires every result from that server.

Badness display-math explanations require both original endpoint findings,
a matching pair and a real blank line outside literal regions. Conditional
source retains the original reports. Code and comment filters run after
this step. The panel and its CLI readout share the filtered rows.
### Blood inline completions

Typing schedules one delay per window. Control-Space starts the request
immediately. The editor keeps the caret and the same input responder while
the language server starts, answers and hands over the choices. The owner,
revision, caret, service and request must match. The display carries its own
ticket so neither a delayed click nor an older dismissal can choose or hide
a newer result. Moving the caret, changing the source, losing focus or
leaving the document cancels the pending work. A disabled or unavailable
language provider still permits local snippets.

While project fonts are being indexed, a cold Tinymist request can wait
for that scan's ticket. Only its matching return can restart the request.
An edit or tab change drops the wait and leaves other scan users alone.
A local font list also owns the catalog generation. The renderer loads at
most the ten visible family specimens. Embedded TeX edits own an exact
span in the displayed source. Quoted literals use the miTeX escape map.
Raw fragments and projected dollars use source offsets directly.

A contiguous word edit can keep a stable server response. Each keystroke
gets a new revision, caret and display ticket. The owner keeps the original
UTF-16 cursor and the shortest shared prefix. Only main ranges covering
the whole changed part can move with the cursor. Additional edits that
overlap it invalidate the row. Leaving the word or provider starts over.
Local providers recalculate their spans immediately on those keystrokes.

Accepting a choice consumes the ticket before applying its changes.
Snippet fields and additional edits are rebased together. Undo restores
the original source including any generated TeX package imports.

### Blood bibliography checks

A BibTeX tab with lint enabled owns a short delay, then a child process,
then the completed findings for that revision. Only the running token and
current document key can finish the check. Edits, changing tabs or disabling
lint discard the old findings and cancel any delay or process. Formatting
uses the independent format request and its existing save and undo rules.

### Blood citation import

Query owns the search text, provider choice and any ranked results. Review
owns the BibTeX draft, proposed key and its manual override. Back returns to
the saved query. Copy validates only the draft and key. Apply checks the
original source revision and selection if insertion is requested. It checks
the destination for unsaved edits and a changed file identity, then compares
the reviewed bytes again during coordinated replacement.

Network lookups and large bibliographies each use a cancellable child. A progress dialog consumes
only a final reply for its own window and token. It defers unrelated events
to their owners. Escape and closing the dialog cancel the process. The
completed receipt has no pending import. A lookup receives only the query,
source and selected result. Changing the source preserves the results.
Editing the query discards them. The isolated CLI disables network access
for citations. The separate test binary serves fixture responses only.
Source undo never rolls back a published bibliography entry.

### Blood LaTeXdiff

The form owns the options and all three paths. Its suggested output follows
the newer file until explicitly edited. Generate starts one process with a
window token and a deadline. The worker owns any temporary copy of the
active unsaved source and removes it on success, error or cancellation.
The inputs must retain their file stamps and the active tab its revision.
Only an admitted success can exclusively install the new file. The new tab
then owns its independent PDF export and preview.

### Blood project renames

Quick Fix owns the naming prompt. The project scanner runs as a separate
Blood process. Its ticket binds the process to the initiating document,
revision, selection, workspace and pinned tab. Cancellation drops the
ticket before stopping the child. Stale, duplicate and unrelated results
cannot consume another request.

A successful scan returns literal byte ranges and an owner key or file
stamp for each inspected input. Review keeps the proposals private and
changes only its displayed file or layout. Apply rechecks the complete
set, including unaffected files, before opening or editing any tab.
Each edited tab has an independent history entry and autosave token.

### Blood numbered references

Quick Fix associates the selected prose range with the current source key.
Only the preview owner's retained artifact and matching build inputs can
supply label numbers. Auxiliary inputs are confined to the build directory.
The source kind takes precedence over a compiler anchor and configured
prefixes. Repeated keys, multiple candidates and suppressed equations cannot
authorize a change. The reviewed plan includes any required preamble edit.

### Blood math conversion

The source key and selection own Quick Fix and its nested choices. Escape
inside the math or bracket picker returns to the original actions. Closing
the parent discards all proposals. The context menu is dismissed whenever
its source is replaced. Conversion recomputes the innermost formula and
binds punctuation, label changes and preamble edits in a single transaction.
Arrow changes use a separate review before mutation.

Formatting after conversion belongs to the new document revision. It never
requests a save. Only a current formatter reply joins its history entry to
the conversion. An edit, tab change, disabled preference or table session
cancels that work without grouping later typing.

### Blood TeX fixes

Autofix, Quick Fix and the two optional save triggers share a per-document
job with a revision, token and intent. A later operation for the same owner
cancels the old job. An automatic save can finish for a background tab.
A quick fix or explicit command requires the same active source. Settings
changes, source edits and closing the document retire the pending job.
The matching final event consumes the job before any controls appear.

The provider only receives source on stdin. A fix with several ranges is
admitted together. An invalid UTF-8 boundary, protected span or conflict
discards the whole group. One history step holds all accepted fixes.
Manual save retains the user's source on disk before starting the optional
fix pass. A second durable save checks disk contents before formatting.
The automatic path consumes the save ticket before applying corrections
and suppresses any recursive save.
### Blood preview and asset windows

A new preview owner or source path starts at most one background read
of the matching PDF for a Typst source or resolved TeX root. Each window
holds one pending ticket and a separate candidate archive. Owner departure,
a successful live render or window closure cancels the ticket. The worker
checks it while reading and again before delivery. Blood consumes the
matching request once. A missing or unreadable file leaves compilation
alone. A displayed sibling has revision zero and a Saved PDF label.
It cannot satisfy a live render receipt, source mapping or export. A failed
build keeps the cached pages. PDFium and Tinymist replace them through
the same texture handoff used for later edits.

An explicit source jump carries the projected caret into the next layout.
The editor leaves it in place within the middle third. Otherwise it centers
the visual row and clamps to the scroll range. Typing and arrow keys keep
their usual edge reveal. Turning off the seek animation leaves placement
unchanged.

The last typesetting source and an explicit pin survive switching to an
asset. An open asset and the compiled document own separate archives,
render generations, caches, navigation histories and scroll positions.
Raster tickets are even for the document and odd for the asset. The
decoder checks archive identity before queueing pixels. Replacing one
archive drops only its own responses.

The UI removes a matching raster request once, checking the pane and any
active link ticket. A stale reply discards only its own native frame. An
accepted frame must match the bounded pixel dimensions. PDFium paints
into an anonymous mapping owned by the immutable result. On the UI thread
Blood UI copies those rows to Metal before the mapping is released. The
window records the new texture slot before drawing, invalidating old
snapshots that used the same slot. Image adjustments still take writable
bytes. Neither cancellation nor a failed upload evicts a displayed page.

The primary pane can host source, an image or a standalone PDF. The
secondary pane hosts the designated document. Hiding a viewer retires its
controls and returns keyboard input to a visible owner. Resizing, replacing
an edition and changing colors can present older textures for the same
owner. Only an exact current raster satisfies readiness. Different owners
and different window hosts never reuse these textures.

Image files decode from the archive snapshot in a bounded Blood worker.
The archive owns cancellation and the most recent request for its pixels.
A retired archive cannot deliver to the new tab. The unmodified straight
RGBA result is cached on that archive, so resizing and toggling image
appearance do not read or decode the file again. Oriented images, oversized
thumbnails and unsupported formats use the ImageIO fallback.

A preview and a standalone PDF each own a movable controls panel and search
field. A query moves from idle to a debounced wait, optional indexing and
a scan, then to matches or failure. Replacing or clearing the query retires
its timer, navigation intent and scan. Only a matching scanning ticket can
admit a result once. A waiting Enter belongs to that ticket. Typing changes
overlays without invalidating the archive or its textures. Each scan yields
the shared PDFium queue every four pages.

A Tinymist edition can request a single private text layer shared by its
outline and search. Recheck the server, generation, source key, project
inputs and process ticket before attaching it. A different page count or
incompatible visible page sizes reject it. Cancellation releases the private
directory and cannot change preview or export jobs. A new edition of the
same document reruns a visible query. Another owner starts with empty state.

Docked rendering uses the main Blood UI host. Detaching invalidates those
textures and opens an independent surface at the current page. Only that
surface can receive new document textures while detached. Docking releases
its textures before closing the host. A visible asset always paints in the
main window. Popup coordinates exclude the toolbar when mapping to page points.

A local documentation lookup is owned by the current document key and
one process token. Changing the document or cancelling the search stops
the lookup. The first matching reply produces a list of regular files.
Selecting an entry rechecks eligibility before opening the new tab.
### Blood miTeX notation

An ordinary Typst tab retains a cached eligibility result. Enabling miTeX
validates its bindings and converts simple markup calls, retaining exact
originals and the active package version. A mode transition remaps selection,
advances the revision, drops the former history and derived UI state, and
restarts Tinymist. Preferences apply independently of a tab's active pin.
Manual toggles leave auto-enable unchanged.

Each projected revision has one snapshot. A successful snapshot owns
ordinary Typst, equation spans and the bidirectional UTF-8 byte map. An
incomplete snapshot retains its editable spans and failure reason. Saving,
publishing and disabling require a successful snapshot. The previous
preview can remain on screen. Undo, redo or further editing re-evaluate
the revision. Reloading incompatible disk text returns to ordinary Typst.

The saved baseline, Git comparisons, project compiler overlays and
Tinymist requests use canonical bytes. The editor and
history own the visible text. Diagnostic admission checks the exact
owner and version in projected mode, including after switching notation.
Edits from a service must either map to unchanged literal spans or survive
a full conversion before becoming one editor transaction.

Each valid snapshot with equations also owns a private TeX string and
a sorted table of visible and virtual payload spans. TexLab and Badness
open a virtual URI with no file on disk. A diagnostic must belong to
the exact service, URI and revision and fit inside one equation. Markers
and diagnostic guards stay invisible. Clearing the last equation, leaving
the tab or disabling the relevant provider retires its private document.

The active format request records which representation it sent. TeX
formatting and checks have separate switches. Badness may stay open for
formatting while its findings are suppressed. A reply must preserve every
ordered pair of unique markers and dollar delimiters. Only the interiors
of unprotected equations can change. Outer whitespace, Typst prose and the
inline or display choice survive. Any invalid pair fails the entire edit.
A changed owner, revision, tool configuration or new request cancels the
old request before applying or saving any changes.

### Blood handwriting recognition

Each window retains its sketch and bounded stroke history. A new stroke,
clear, history change, engine selection, language change or document switch
invalidates the previous generation. The workspace cancels its scheduled
delay or running child and accepts a newer generation from the active
owner. An empty request closes the job when the shelf or sidebar hides.

After 170 ms of inactivity the waiting request hands its payload to a
single local worker. Only a running request with the exact token and
active owner can publish choices. The canvas also checks the generation.
Picking a choice rechecks the document, generation, notation at the caret
and index. The symbol and any preamble edits share one history entry.
Text changes outside the equation can leave the sketch and results intact.
The recognition list sits over the top edge of the full drawing surface.
While a stroke or recognition is pending, the last result for this owner
and notation can still paint. Only a tap on the same result generation
can insert. Travel of three points starts a stroke at the original press.
Clearing, hiding or changing the recipient retires the old result.

### Blood prose and spelling actions

The active owner, revision and settings determine one request per window.
After the typing delay, a cancellable Blood worker maps markup to prose
and records literal byte runs. The UI retains previous findings as
non-actionable rows until completion. Owner departure retires those rows.

The personal dictionary belongs to the user. Loading an older profile
retains its words under `user_dictionary` and discards the retired
checker’s settings. A current dictionary takes precedence. Reading a
profile alone does not rewrite it.

Corrections require a current range in one literal run. Fix all coalesces
duplicates and skips ambiguous and overlapping edits. Each Settings
window owns its own marks over the union of current spelling findings.
Disappearing words lose their marks. Applying a batch rechecks membership
before publishing preferences to every window.

### Blood LTeX+ checks

Each prepared revision has a ticket. The CLI waits until LTeX+ finishes or fails.
It rejects a changed document. Spelling actions recheck the finding ID,
current owner and revision. Manual edits, explicit saves and autosaves
use the same filtered LTeX+ results. An immediate correction and a Badness
subprocess each install a report token before doing work.

The LTeX+ client moves through stopped, starting, ready, checking and
reviewing. The process owns its own token and deadline. An explicit check
gets a unique virtual URI since the server can omit document versions.
Only a matching URI during that check can contribute diagnostics.
Each quick fix also needs its own pending ID, exact range and document.
Repeated and stale actions cannot settle a newer check. At most 32 actions
are requested per check. Results can outlive the bundled JVM. Its idle
timeout releases the connection, and the next revision starts it again.
Changes to writing settings retire both clients. A failure remains visible
until restart or reconfiguration.

The bundled LTeX+ document checker and completion provider each hold a
lazy language identifier. Fixed-language checks leave both cold. An
automatic request initializes the corresponding identifier once and can
reuse it until the JVM retires. Changing back to a fixed language bypasses
the identifier. A missing or corrupt overlay selects the original classes
on the next launch. Custom servers own their own classpaths.

Restore and Redownload run under the initiating window's cancellable
progress dialog. A successful response returns the name of a verified
installation. The active pointer can change only after the window accepts
its completion and checks the previous pointer. A cancellation, stale reply
or integrity failure leaves the previous installation active.

### Blood file changes

The binding of a tab owner and file path owns a notification token. Reordering
or editing the tab keeps it. Closing, changing the path or replacing the owner
retires it. The macOS service watches the file descriptor, reattaches after an
atomic replacement and observes the parent when the file is missing. Events
coalesce into one delayed sample. The observer permits one background read at
a time and ignores any sample superseded by another event.

The window checks the token, bound owner, path and file stamp again before
using a result. A matching save echo is inert. A clean document can accept
changed bytes, remapping its selection and refreshing the associated preview
and diagnostics. A conflicting dirty document retains its editor text and
saved base. Save checks the original bytes again before committing. A missing
or unreadable file never clears the document.
### Blood TeX build recovery

The preview and export lanes each own a build snapshot and one process
token. A result must match its token, source revision and every input
before it can start recovery or publish a PDF. The system driver owns its
reruns. Direct builds have a two-pass cap. Tectonic manages its reruns.

Within a build or cache query, a universal macOS Biber first runs in place.
Exit 255 plus its specific lipo extraction error authorizes one native slice
in a unique directory owned by that invocation. The retry keeps its arguments,
cache and process cancellation group. Custom scripts and thin executables pass
through. Releasing the enclosing job retires its scratch files.

An admitted failure replaces the last compiler output and Problems together.
A header click carries that build token. A matching click opens a read-only
snapshot in the same window. The viewer keeps up to 128 KiB of console text
and the Problems list condenses complete Tectonic tool failures. A successful
build, new setup error or project departure clears the output action.

A Biber control-file mismatch can request one package retry for the default
Tectonic bundle. A failed PAR launch can request one private-cache retry.
Each retry gets a new token and reuses the original project mirror and tool
adapters. Each package selection checks the expected
control-file version and refuses to replace a locally supplied package.
A cache retry preserves staged files. Success, cancellation or failure
retires the snapshot unless it is retained by the preview.

Only a verified PDF from a still-current build can persist a successful
recovery in the profile. Up to 32 hints store an identity digest, control-file
version and private-cache choice. The digest covers the project entry,
compiler and Biber settings, actual executables, and installed and local
styles. A change forces discovery again. A stale package mismatch retires
the hint and mirror and allows one fresh build. Custom bundles bypass
this lookup. A private cache is recreated for each build that needs it.

Manual reset needs confirmation and a separate cancellable cache query.
The service checks for live and terminating TeX jobs before accepting the
cache path. The directory must match the user-owned Biber cache layout.
In isolated sessions the only eligible root is the query’s private folder.
### Overleaf in Blood

The window owns one worker token and root. On departure it retires that
worker. A retained working copy has an exclusive session lease. Directory
handles and no-follow operations confine the worker to its root. Its browser
process has its own token. Each main document has a generation. Only the
bound project's top-level page receives the bridge. Sign-in, departure
and reconnect retire the previous generation's publishing authority.

Blood UI owns the helper window and its event loop. A WebKit view uses
the working copy’s profile identifier for persistent website data.
Temporary and isolated sessions get a nonpersistent store. An isolated
session installs loopback resource filters before loading the page.
Each project document binds a fresh key to the top frame at injection.
Messages must come from that view, frame, origin and project path.
Commands require the active epoch and generation, then recheck the key
and location inside the page. A committed navigation drops the binding.
Closing the helper detaches the script handler and releases the view.
Malformed and truncated transport frames cannot publish edits.

Opening, sign-in, listing, downloads, connected and saving are exclusive.
The download phase requires both the server's connected event and the
expected identities on disk. A lost connection schedules one backoff
timer, from five seconds through one minute. Explicit Disconnect clears
the timer and checkpoints the offline preference. Reconnect must verify
the project and its files again before publishing any saved drafts.

The on-disk descriptor and session are version 1. The version 2 document
journal records an ancestor, optional draft, optional comparison and saved
queue flag. Replacing a working source first checkpoints one predecessor.
Recovery selects the intended version only if disk bytes agree. Each
publication owns an ID, request number, baseline and exact submitted text.
An acknowledgement for an earlier request cannot consume a later one.
A changed draft survives acknowledgement. A review also requires the
specific journal digest and tab owner. Save resolves the reviewed conflict.
Cancellation or a newer comparison keeps the conflict available.

The CLI's wait operation first sends a numbered request through this same
worker queue so a previously connected state cannot satisfy a later Save.
File operations use a separate sequence of idle, sent, replaying and
verifying phases. The worker checks the current epoch, page generation,
project listing and affected file contents. It stages incremental listings
and file events that arrive before the matching HTTP receipt. A bounded
replay admits the confirmed identity and path. The window rebinds tabs
only after the new or moved entries finish downloading. Changed destinations
are never replaced. Deletes move the local item to a unique recovery path.

Each upload uses a private snapshot of the explicitly chosen attachment.
Only an acknowledgement for the next byte offset can advance the transfer.
A tree revision invalidates partial downloads. Every affected descendant
of a renamed directory must finish its new download before another file
operation can begin. Departure retires the request and all partial bytes.
### Overleaf collaborator navigation

The worker accepts a bounded replacement list for its current project,
browser epoch and page generation. Remote positions require the active
document identity, matching UTF-16 length, matching source fingerprint
and a valid text boundary. A sparse offset index belongs to one local
revision. No remote caret can write a file or change the undo history.

A click arms a one-shot seek. Its ticket expires on a second click,
departure or local navigation. The second click starts following that
participant without changing the local selection or broadcasting the
remote position. A third click, local navigation or loss of that peer
stops following. A late timer from an earlier gesture cannot move the
caret. The renderer reports only the collaborator marks in the current
viewport and discards their geometry before each frame.
### Overleaf source availability

The project worker admits a source path after checking the journal and
working copy. A verified persistent document can still be edited offline.
A temporary workspace can show the first document early, but changes
wait for the complete tree and all binary downloads. Navigation away,
sign-in or a lost connection revokes that permission. An unresolved
conflict admits only its explicitly reviewed draft and owner.

Revocation cancels completion, formatting and pending fixes. Autosave
resumes only for retained dirty owners after access returns. The read-only
notice belongs to the active owner and a single timer ticket. A new
reason or successful reconnect clears the old notice. Closing a temporary
workspace checks the latest outstanding local checkpoint ticket as well
as acknowledged worker state, unsaved tabs and pending remote saves.
### Deferred Overleaf file changes

When disconnected, the worker queues a move, rename or deletion by exact
identity and path in the existing workspace session. The live worker keeps
an independent record of the affected contents and destination identity.
On reconnect, complete hydration, write permission and a drained text queue
are prerequisites for offering a change to the window.

The offer has one ticket scoped to the browser epoch, page generation and
project listing. Dirty tabs under the affected path block delivery. Changed
contents and requests restored from disk require confirmation. A different
owner at the same path cannot inherit an earlier request. Forgetting a
request changes only the session. Before a server request is dispatched,
the worker retires the queued record durably and transfers ownership to
the ordinary file operation. An uncertain reply cannot replay on restart.
### Incoming Overleaf moves

The worker validates the incoming tree and prepares source, asset and
journal checks before moving any file. Each destination must be vacant.
A failed move rolls back earlier steps against the exact bytes they wrote.
Only a successful listing produces path updates, in batches of at most
256 files. Empty moved folders can be retired. Untracked contents stay put.

The window keeps tab owners, draft text and preview pins, installs new
watch subscriptions and then checks for changes that arrived during the
transition. An unchanged source keeps its history. A clean remote revision
maps the selection through the edits and discards stale undo entries. A
dirty draft stays available for explicit comparison.
Each Overleaf transport opts into an orderly stream shutdown. Closing
the editor or leaving a project stops new deliveries, closes the worker
input and allows it to close the browser profile before the temporary
workspace is released. The browser and worker have separate bounded
shutdown deadlines. A timeout falls back to normal task cancellation.
Other commands retain immediate cancellation.
### Blood Problems and Activity

The selected panel and the keyboard owner are independent. Explicit
panel selection, a header click or a click in empty panel space takes
focus. A diagnostic publication alone leaves focus unchanged. A panel
query owns text input until Escape, a focus change or a panel transition.
Closing the panel or using F6 restores the editor when it is visible.
The two lists retain their own filters, grouping and scroll positions.

Problems caches a searchable entry for each publication row. Filters
project those rows into group headers and original indexes. Replacing
the publication drops the keyboard selection. A jump or correction
carries the diagnostic ID to the workspace, which checks that the
document owner and revision are still current. Activity observes
existing work after events while visible. Only changed inventories
are published. Opening the tab never starts integrations or a polling
timer. The modal job owner publishes its own start and completion,
including cancellation. Wrapping and scroll changes leave the underlying
services alone.

Blood projects each service into a single Activity state. Live preview
follows the current viewer request, including a single refresh while
paused. The language server may remain connected when its viewer is
inactive. Export PDF follows the independent save job and receipt.
Markdown uses the Typst and PDFium entries while it is rendered.

### Blood terminal focus and shutdown

Opening Terminal for the first time starts one shell. After that the
window requires New or Restart to start another. Closing the last pane
retires its PTY, readiness watches, tick, palette reply and drawing
surface. An empty panel stays off through layout and tab changes.
A natural exit keeps the final grid available for copying or restart.

A pane owns its search, match position and last closed query. Clicking the
grid transfers keyboard focus while keeping the active results. A safety
prompt supersedes search. The prompt must finish before another search
can open. The click target for the query comes from the rendered BTerm
scene. Pointer presses, drag motion and releases carry the same terminal
ID. A switch or a close discards pending input for the departed owner.

A subscribed shell receives one report when the effective palette
changes. An explicit one-shot drain delivers that report even if the
client produces no output. Equal palettes preserve terminal overrides.

## Blood viewport geometry

Each document preview and asset view owns a scale, cumulative page heights,
horizontal offset and vertical scroll. A divider press retains the top visible
page and page-local coordinate. The last move and release apply that same
anchor. A wheel zoom anchors at the pointer. A requested destination wins
over either anchor. Gaps retain their size in points.

With zoom snapshots enabled on a Tinymist view, a scale change enters
`New`. The window schedules one deadline and records `Settling(ticket)`.
Each further scale change supersedes that ticket. Only a matching expiry
can return the current view to `Idle`. Disabling the preference cancels
the delay and releases alternate sizes. A held divider or unsettled zoom
can display a resident page at the new size. It defers missing raster work
until both conditions clear. A retained texture counts as presented while
the current-size texture determines readiness.

A Tinymist page batch belongs to one server, source revision and included
file generation. A higher-resolution request also names one page and a
density. It uses the same export slot and cancellation path as the base
image. Missing pages take priority over additional detail. The host checks
the supplied PNG dimensions against the existing physical page before
replacing the bytes. A late export cannot replace a different generation,
and a neighboring batch keeps any higher resolution already available.
An error on the additional export lets the current edition use the
original images without retrying on every frame. Pausing or hiding the
viewer cancels the export and releases the pending page request.

### Automatic preview navigation

Each edit replaces the previous follow ticket. The ticket records the
source key, selection and displayed root key. Navigation requires all
three to survive the delay with the correct language preference enabled.
LaTeX waits for the exact SyncTeX inputs. Typst binds its reply to the
active Tinymist server and generation. A manual scroll, page change,
explicit reveal or source selection retires the automatic request,
including a running SyncTeX process. Automatic jumps do not add history
or a visual cue. Explicit jumps remain independent of both preferences.

### Explicit reveal

A source context menu stores the original UTF-16 hit, including a hit
inside a selection. The editor converts it through the current folded
projection when the action runs. The preview stores page coordinates
alongside its owner, revision, server, generation and PDF path. A click
can only resolve against the same visible page. Docking retires the
detached window’s menu. Changing gestures clears in-progress click counts.

Each destination owns an independent cue. An explicit reveal starts
`Waiting` only when enabled. The first visible caret or painted page starts
`Showing(start)`. A monotonic clock and a single pending frame deadline
advance the current cues. Selection changes, owner changes, a hidden pane,
disabled cues and elapsed time can retire the animation. A stale tick
cannot start a new one. The view requests no more ticks when both are idle.
Rings share this deadline in both panes. The echo starts 300 ms after
the leading ring. For cues shorter than 600 ms the echo starts halfway
through, so both rings have time to appear before the configured end.

### Comfy paper

Shared Comfy background and text switches are the default. Enabling
separate choices seeds missing light and dark values from the shared
switches. Each mode retains its own settings. The View command updates
the active interface theme in separate mode. The settings sample and
each viewer then apply their existing page color and inversion rules.

Matching Comfy paper and the editor share one window gradient. Neither
surface paints a second wash. Opposite-polarity pages, inverted previews that switch polarity
and non-Comfy previews use opaque paper. A coverage change invalidates
outstanding raster tokens even when the RGB triples stay identical. The
last texture remains until a current one arrives. PDFium supplies real
glyph coverage on an empty canvas. Tinymist supplies a flattened PNG
per page, so the worker removes the default white matte and unmattes
neighboring edge pixels. A white area inside that PNG cannot always be
distinguished from white paper. File images and hover cards keep their
own backgrounds. The exported files never change.

### Printed equation tags

A compiled, current source directory can add targets to its matching preview
archive. TeX supplies the counter, auxiliary page and optional named anchor.
Typst supplies a measured display-equation counter and point. Duplicate
definitions, unprinted numbers and provisional directories do not qualify.
A pending source scan retires tag actions before any new lookup can start.

Each edition progresses from empty to an initial list of at most 4096
printed strings, then to one page lookup at a time. PDFium maps destinations
on its serial queue and checks at most 128 tags on a page of up to 65536
characters. It discards inline neighbors, ordinary hyperlinks and ambiguous
occurrences. The renderer retains at most twelve lists of rectangles.
A new directory cancels the active tag request. Only the exact archive,
request and page may admit a reply once. Regular annotation cards keep
their own identities through that transition.

The shared hover delay checks current page geometry. A tag card prefers
a position clear of other targets. Clicking its text requires matching
press and release, the original label slot, directory ticket and live
entry document. Moving to an adjacent tag schedules that tag immediately.

### PDF link previews

The PDFium queue enumerates links on demand for visible pages. One lookup
per paper can be pending. Replies must match the document archive, surface,
page and token. The view caches up to twelve annotation lists, each bounded
to 512 entries. A document can resolve up to 8192 named destinations.
Multiple names for one destination prevent automatic citation resolution.

Hovering a link enters `Waiting` with the page token, annotation index and
deadline ticket. Only a matching deadline with a still-visible target opens
a card. Its viewport, drag and double-click tracker are local to the card.
The popup raster has a separate slot so it cannot evict the same page's
main texture on admission. Pointer departure, closing the preview or a
new document edition clears the hover. A citation heading resolves its
key against current project source and bibliography buffers on click.
It never treats PDF strings as filenames.

A directly opened PDF owns its own link catalog and deadline, even if
there is no compiled preview. A pointer arriving before first paint can
enter Warming. Looking waits for the matching geometry and annotation
reply. PDFium maps the printed page through its crop box and rotation.
Exact hits take priority over the narrow margin around small internal
links. A local GoTo or a fragment naming a page or destination can open
a card. Remote GoTo actions never supply a page in this document.

The reader highlights the active anchor while Waiting or Open. Its card
and heading navigate within the PDF without resolving a project label or
source file. The destination page's transform travels with the accepted
card raster, so different links can reuse one texture with independent
positions. Enumerating a contents page never loads each target page.
Dismissal, tab replacement and scrolling cancel the pending hover.

Tinymist starts with a cold annotation index. A pointer over a rendered
page enters Warming. A matching deadline enters Looking and shares
Find and Outline’s PDF for that generation. A second move is unnecessary.
The pending point must still belong to the same page rectangle and scale
when the annotation list arrives. Leaving, scrolling, changing palette,
switching editions or detaching cancels the hover. The search field may
close while a hover still needs its index. A failed index can be retried
after dismissal.

A destination opens a zoomable page card. A unique Typst destination or
TeX auxiliary anchor can resolve a label against the current project
ticket and preview key. A label press navigates source and a separate
page control navigates the preview. The Typst counter worker includes the
page and coordinates of each labelled heading, equation and figure. A PDF
without an anchor can match a unique position from that exact archive or
Tinymist generation. A new counter result cannot redirect a held press.
An unmatched destination can reveal the source with SyncTeX or Tinymist
when the renderer supports it. A web address opens only a literal
text card. One in-flight popup raster per paper has a four-megapixel
limit and its own hover ticket. A stale reply cannot replace another
card’s texture. The main page and the last ready resolution stay visible
while a zoom request is pending.

Local links have an independent file card on each paper. A valid hover
moves from Idle to Resolving with the annotation ticket. The workspace
checks the active PDF tab or exact published source and renderer edition.
Typst also requires a literal URL in the source. Reading owns a fresh
request and a cancellable archive slot. Leaving, changing the document,
moving the pane or closing the window retires it. Only the active request
and ticket can transition to Ready or Unavailable. A late image is
discarded before texture upload. A card never controls a new document.

The worker permits non-hidden regular files inside the workspace. It
refuses symlinks, hard links and files over 8 MiB. It checks the opened
descriptor, bounds excerpts to eight lines and thumbnails to 840 × 600,
and renders only the requested PDF page. Opening the heading requires
both the initial press and release on that ready card. The path, file
stamp, active editor and preview owner are rechecked on navigation. The
source stays pinned while the target opens at its line and column or page.

### Blood local file history

A window's Revert To comparison belongs to one active source revision
and its project inputs. Selecting a side replaces the comparison ticket.
Only the two selected revisions are read. The full read-only diff uses
the same wrapped line layout as the refactoring reviews. The source
selection and live renderer stay separate from the historical preview.

A PDF request enters `Compiling` with a side, private directory and
compiler token. Only its own completion for the same inputs may open
the version in the asset viewer. A successful render retains the directory
until the viewer closes. Failure releases it and leaves both sides available
for another request. Switching sides, changing inputs, closing the pane
and leaving the window retire active work and release historical pages.
The document preview then resumes at its own position.

Restore checks the ticket, write access and saved file bytes inside file
coordination. It must checkpoint the existing bytes and any confirmed
unsaved draft in macOS version history before exchanging files. On a
conflict or a checkpoint failure, the editor remains unchanged. A successful
exchange replaces the same tab in one edit and restarts the live preview.
### Blood branching undo

A typing run records a revision, leaf node, byte caret and monotonic time.
A stroke within one second at that same caret and revision can amend the
same leaf. Ordinary input applies the new patch first, including fold and
projection updates. Composing the two patches then keeps the first undo
cursor and the latest redo cursor. Every changed stroke publishes a fresh
revision. A paste, source navigation, tab change, history move, snippet
session or intervening edit separates runs. Vim has its own grouping.

The visible graph receives parent indices and a current index for one
document key. It lays out sibling subtrees in reusable lanes. Manual scroll
persists across redraws. New nodes and branch moves reveal the current node.
A context action carries both the key and the target index. Retired targets
cannot apply to a new source. A comparison materializes only the chosen pair.
It owns the read-only diff while the document and disk remain untouched.
Selectors replace its ticket. Escape and owner changes remove both markers.

The graph requests notes for the visible parent indices and a small
scrolling margin, capped at 256 edits. A request belongs to its document
key, request number and ordered page of node IDs. Scrolling out of range,
hiding the section or changing documents retires the pending page. An
amended typing run has a fresh key even though its node count is unchanged.
The last completed page and the pending request have independent
lifetimes. While refreshing, paint a previous caption only for the same
owner and node ID in a compatible tree. Its old revision has no caption
hit target. A tree reset, owner switch or hidden section drops both pages.
The local reply cannot affect grouping or move the cursor. It carries a
bounded excerpt of each change and preserves missing dates. Only numeric
timestamps cross into local calendar formatting. The history report omits
excerpts.

Visible branch lanes have priority over labels. As the sidebar narrows,
timestamps give way first, then the labels become a note on hover or
keyboard focus. The graph and comparisons retain the same coordinates.
Floating messages share the status bar's text origin. Opening or resizing
Undo History and bottom panels leaves that origin unchanged. Sidebar ink
under the stack dims while it is visible and recovers when it fades.

### Blood project changes

One workspace ticket owns the native filesystem stream, root descriptor
and a cancellable refresh timer. An open tab separately owns its vnode
binding. Atomic replacement reopens the same path. An absent path follows a
surviving file only if the descriptor, device, inode, destination stamp,
project and file type agree. Root moves rebind all matching tabs and retire
the old subscription. A newer subscription rejects both old batches and
old timers. The observer skips private storage, Git internals and build
output. There is no recurring scan.

Each eligible batch advances the build input generation before deferred
work starts. This rejects exports launched even between successive
batches. Explorer, project fonts and compiler refreshes share one timer.
Tinymist reopens its current in-memory source to refresh its dependency
graph. The document revision and edit history do not advance. The driver
exposes only the subscription and work state through `watch`.

### Blood disk conflicts

An explicit conflicting save captures the document key, path and saved
baseline. A review owns one observed file stamp and the text from that
version. The two originals stay immutable. The merge editor has its own
text, selection, scroll position and undo history. It combines disjoint
base-relative edits within a shared scalar comparison budget. Overlap or
ambiguous work requires an edited draft. Escape changes neither original.

Taking the disk version checks the stamp and content. Editor and merge
writes check both again inside the coordinated replacement. A newer file
expires all three choices. A hand-edited draft survives the retry for
explicit review. The app adopts a merge only after replacement. An existing
missing-file prompt cannot authorize replacing a newly created file.
Reviewed writes skip automatic reformatting and remain undoable. An
automatic save never opens the comparison or overwrites an unexpected file.

### Blood packaged services

A build first selects Zstandard separately for each CPU. An explicit
prefix takes precedence over sources. A source build uses a local cache
keyed by architecture, deployment target, build script and source contents.
With neither option set, the build can reuse a compatible local archive.
An incompatible explicit choice fails. Only a complete archive whose
object files target a supported macOS version can reach the link step.
The resulting executable must match the app minimum in `native/macos.version`.
Packaging checks each selected helper and each slice of the final binary.

A standalone build checks the manifest and each target payload, signs
the helpers, then compresses each helper and PDFium separately. The
signed bundle records sizes and SHA-256 digests for both representations.
Packaging runs the two preflights in a temporary home and verifies the
signature before publishing. A moved app resolves its own resources.
A missing bundled tool fails closed unless the user chose a replacement.

Status probes resolve the archive without expanding it. Starting a tool
or opening PDFium materializes just that file. A batch export finishes
after verification and publication, regardless of the editor’s preview
preference. Image assets and Tinymist PNGs can use the serial render queue
without loading PDFium. Opening a PDF or building a PDF search index loads
the library.

The cache uses a private directory per executable digest. A process
holding its lock checks the existing file or streams the archive to a
bounded temporary file, verifies it and publishes it by atomic rename.
Concurrent callers reuse
the result. A metadata change forces a new check. Invalid entries and
links are replaced without following them. The explicit toolchain check
prepares all six executables. The full resource scan runs only on explicit
runtime preflight.

Standalone LTeX+ launches, repairs, leases and download management use
the same writable helper root outside the signed bundle. A private driver
profile selects a private helper directory before any workers start.
The bundled archive, active generation and staged repair are independent.
The development checkout continues to use `blood/out`. In a universal
application the process architecture also determines which six helpers,
PDFium, Java archive and current Java installation marker are valid.
Each architecture’s repair or cleanup only acts on its own generation.

### Blood local document writes

Each window keeps independent writes keyed by a fresh ticket. A job owns
one tab, revision, previous path, destination and immutable source snapshot.
Another save for the same owner or destination and a rename affecting either
path are refused while it is active. Typing and other tabs remain available.
A worker stages bytes in the target directory and verifies the disk baseline
inside file coordination. Cancellation and the transition to atomic replacement
share a lock. After replacement starts, cancellation can no longer win.
Closing the host cancels outstanding work and drops late replies.

Only a matching ticket can consume a job. A changed owner or path rejects the
receipt. A changed revision updates just the saved baseline, preserves the
newer text and undo history and re-arms autosave if needed. File observation
ignores a matching self-write. An unconfirmed directory sync records the
replaced bytes but cannot close the document or start follow-up work.
A manual conflict reopens review only for the same active revision. Automatic
and background conflicts keep the draft and report a manual review instead.

A successful current manual write may request autofix, then formatting.
Each follow-up save carries its own report identity and cannot restart the
chain or complete a newer report. Save before closing the active tab and
Vim write-and-quit require the same current owner and revision. Quit during
writes stores a snapshot of the windows, tab keys and outstanding tickets.
It resumes once after all requested writes are durable. Changed selection,
new work, edits, failure and cancellation drop the request. A close click
during a running save never becomes a delayed action. Explicit disk review,
whole-window discard approvals and connected Overleaf writes retain their
separate confirmation paths.

### Blood saved undo checkpoints

Each local file save dispatches a private worker with its own job token,
disk identity, content digest, projection and immutable history snapshot.
Edits after Save cannot change that snapshot. The worker retains the origin,
current edit, recent edits and older representatives. It collapses grouped
edits, validates the resulting tree and respects the 12 MiB source budget
and 32 MiB archive bound. Publication checks the disk identity twice and
renames a synced temporary file. Replaced files supersede older jobs.
Window shutdown allows pending writes a bounded grace period.

An untouched tab can own one active read. A pending write to that path
delays the read. Selection of a different tab cancels it and allows another
try on return. An edit or a new document owner invalidates the ticket.
Undo and redo while reading queue at most 32 steps for this reader only.
A read must still match the document key, path, disk identity, source,
fingerprint and projection before it installs a tree or applies those steps.
An invalid archive leaves the editor unchanged. A graph jump records the
selection being left and updates all preferred edges back to the shared fork.
### Blood status history

Each window retains up to 100 status changes. The current message owns
the bottom bar. Earlier rows use that same width, with a single wake-up
at the hold deadline and 32 ms steps while fading. An alarm ticket
prevents stale timer events from reviving dismissed rows. Hovering the
text pauses fading and arms a separate close target. The text leaves
underlying controls clickable. Dismissal and disabling the overlay leave
the complete log intact. The inline history owns its newest-first snapshot,
selected row and independent list and detail scroll offsets. Copy and
accept use the window's effective bindings and leave the snapshot open.
An owner switch, focus loss or resize releases the snapshot and any
pending press. Reopening captures a new snapshot from the retained log.

### Blood inactive panes

Focus loss arms a single delay owned by the document window. Activation,
an opt-out or a changed delay retires its ticket. The timer can only move
the matching waiting window to capture. Its next frame records the static
pane boundaries before preview and overlay composition. Later frames reuse
those sheets and hit regions. Layout, text or preference changes invalidate
the retained portion. Document updates and background builds keep their
own identities and run throughout.

The terminal stops scheduling texture uploads at the same transition.
PTY reads, resize responses and protocol replies keep flowing. Activation
invalidates the retained panes before input dispatch and requests the
current terminal frame once. Hidden driver windows use the same host
focus messages and expose work counters only in isolated sessions.
### Blood PDF output and Markdown drafts

Each tab owns its last durable PDF receipt and the revision of its last failed
attempt. A private preview can change independently. The export worker owns
the pending state until its token returns or is cancelled. Publication needs
the original document revision, project dependencies and build settings.
A successful write clears the prior error. An older receipt stays stale until
the next successful write. Switching tabs retains those receipts in memory,
and closing the owner discards them. The CLI also checks the last explicit
export request so an older success cannot satisfy a cancelled retry.

The title bar has one save action in every mode. Its adjacent menu resolves
the same preview source and TeX master as the save path. Changing the owner
cancels a pending press and dismisses the menu. A new PDF phase updates
the open menu in place. Automatic and one-off preview work never publish
a destination. A refresh waiting for fonts or Tinymist resumes once for
the matching token and source key. A fresh Tinymist generation permits
only the requested pages while paused. Source navigation stays paused.
Cancellation, changing sources or hiding the preview revokes that permission.
A late render cannot replace a newer edition or change the saved receipt.

The Markdown preamble field owns its selection, scroll and incomplete input
until the Settings window closes. Complete edits and reset use the same
validation and settings update path. A changed preamble invalidates the
previous build inputs, including outstanding automatic and export requests.
### Blood Typst and LaTeX project indexes and source tooltips

Each window owns an idle, waiting or reading project index request. Its
ticket binds the active tab and entry revisions, paths, dependency inputs
and matching TeX auxiliary file. A later request cancels the previous worker.
A reply must match both the ticket and current inputs. Saving an unchanged
file retains its visible results. A splice moves unaffected display cells
while the index refreshes. Provisional cells cannot navigate. Definitions
from the latest compiled project can supply numbers to unchanged sites.
Failed reads retire provisional cells and release the request. An unchanged
refresh that fails leaves the last verified view available. Navigation
checks the live ticket and target source before selecting a destination.
Replacing a view cancels any press or hover tied to the old label indices.

Typst numbering has a separate idle, waiting, reading or settled request.
The first accepted page and the matching index may arrive in either order.
A rendered PDF revision or Tinymist server and edition, plus the dependency
inputs, own the resulting counters. After 350 ms of quiet, one bounded
`typst eval` reads the same staged project and preview inputs. A new edition
cancels the timer or process and releases the staging directory. Late and
repeated replies cannot consume another worker's token. A settled request
can serve an included file without another query. During edits only an
unchanged path, label and excerpt can retain a display number. A new
compiled result replaces that cache. Missing or ambiguous numbers cannot
be inferred from declaration order.

A source card moves from idle to a delayed target, a pending lookup and a
visible result. The local definition, diagnostic or language server must
match the target token. Pointer departure, typing, scrolling, dismissal
and owner changes retire the target. A cancelled language request leaves
the pending set, so a late response cannot reopen a card. The exact
reference filter keeps its own prior sidebar layout and scroll offset.

Each visible Files row highlights on entry without changing the selection.
The full path distinguishes rows with the same name. Moving onto a Git
badge replaces a thumbnail with status. An external drag clears both
the highlight and the card until a fresh pointer move after the drag.
For an Explorer asset or literal source path, the hover delay leads to an
asynchronous thumbnail request. While it loads the row remains visible.
Only a completed result gets a card, sized from the actual thumbnail.
Each window owns one request, identified
by the current tab and the hover ticket. The reader rejects ambiguous
matches and checks the opened file against the canonical workspace. A new
target, owner departure or window close cancels the reader. Only the live
ticket may consume its pixels. The next paint releases dismissed textures.
The native reader permits a playground beneath a `.tiptoptyp` ancestor.
It rejects a `.tiptoptyp` workspace root, any `.git` ancestor and private
metadata within the project, including resolved aliases. The editor,
asset tab and pinned paper retain their independent archives.
A label refresh invalidates indexed label anchors without dropping an
unrelated hover. Scrolling, resizing and loss of focus dismiss the card.

### Blood window appearance and capture

Each `Stage` retains the resolved palette, tint endpoints, material and
effect strength. The editor, Settings, forms, table and detached preview use
standard full-size content. Visible and offscreen stages have the same
title layout. A tint with either endpoint below one needs a clear backing
even if blur is zero. Returning to a solid tint restores the opaque window.
Only the Blood UI host implements those changes. The tint and material
may fade on different axes. Changing just the tint leaves the material
intact. Glass owns its view and optional opacity mask. Soft blur owns either
a window-wide blur radius or a variable filter beneath the Metal layer.
The host caches a successful uniform radius only for the current window
number. A variable filter clears uniform blur first. Its one-dimensional
mask follows the window during resize. A missing filter falls back to
the stronger uniform radius. If the system lacks both interfaces, the
window keeps the requested tint alone. Leaving Soft blur or closing the
window detaches the filter and clears the radius. Off retains the
material choice and both strength settings.
A stage retains the original palette color separately from its rendered
tint. With HDR reduction enabled, the host applies the effective white
level and the material in one update. Standard range and the neutral
layer below Metal are active only for a nonzero effect. The stage limits
bright tint components proportionally, preserving their alpha. Matching
Comfy paper uses that same tint. The document raster and syntax colors
are independent. At 100% only the standard range request remains. Leaving
the effect removes the layer and restores automatic tone mapping.
An accepted full-screen notification suspends both effects and removes
the traffic-light inset. Leaving full screen reapplies the latest requested
values, even if the preferences changed while full screen was active.

The system appearance observer belongs to the live window context. A
queued notification checks its original context before delivery, even if
a new window has taken the same numeric ID. Closing unregisters it. A
window following the system remembers the resolved mode and updates the
editor, auxiliary surfaces and terminal only on a change. An explicit
choice stops following the system. Focus changes also check for a missed
change. Isolated sessions use the same transition with a private input.

A segment or switch commits on release over the same name, value and row.
A slider also accepts motion from its own press. Selecting a palette from
Appearance updates the corresponding light or dark choice and the active
mode together. The current window and workspace overrides are removed on
success. Other projects keep their own choices. An invalid scheme or
cancelled picker leaves the selection alone.

The isolated driver returns the current stage's geometry and paint settings
alongside each app-only Metal image. The separate Mac inspector checks
backing transitions and measures system controls without ordering the test
window in. It writes a second file, preserving the original alpha evidence.
The theme gallery waits for a freshly painted preview after each change.
A resident texture can keep the previous page visible during rendering.
It cannot satisfy that wait. The gallery checks the current palette on
the page as well as the transparent title bar.

### Blood inline menus

A stage owns at most one dropdown. The editor and Settings keep their
normal event loops while it is visible. Opening records an anchor and
the active document owner or setting row. Matching, scrolling and
keyboard navigation stay local. A pointer selection needs a down and
up on the same choice. A query change retires a press and an empty
result cannot commit. The stage removes the menu before dispatching a
selection. Settings checks the row identity and available choices.
The editor checks the document owner and preserves the previous input
target, including terminal panes.

Focus loss, owner departure, resize, Escape and an outside click all
discard the transient menu. An explicit tab, toolbar or category switch
goes directly to its target. Other outside clicks only dismiss. No
dropdown runs its own event loop or creates a native window.

The inline legacy text importer keeps its byte snapshot through resize,
retiring any pending pointer press. Its menu ticket binds the window,
active source, selection and project. A changed encoding discards the
old decoded result immediately. One strict conversion produces either
an error or the entire UTF-8 value. The preview lays out one page of
up to 64 KiB at a time. Confirmation transfers that same value with the
menu reply into a new untitled tab. The original path is used only to
choose the document language. Cancelling or changing the owner releases
the snapshot and invalidates the request.

The Typst document font picker maps the UTF-16 hit through any folded
projection. The workspace checks the literal again in the original
source and owns its byte span until the user commits or dismisses the
menu. Hovering changes only a temporary sample face. A matching commit
edits just the quoted contents in the original revision.

Workflow choices have a separate ticket for each list, including a
submenu and a return to the previous list. The workspace retains the
draft operation, root, owner and revision, selection and allowed values.
The stage receives only the display rows and ticket. Cancellation retires
the matching operation before subsequent input. An answer for a different
ticket leaves the current operation untouched. The workspace checks the
live document, table, access and additional state such as the Git snapshot,
Overleaf session or writing issue before applying an answer. Once consumed,
the same answer cannot edit again. A late provider cannot replace a visible
menu. Closing a dropdown in a form leaves the actual form in progress.

Right-button presses on a Blood UI surface stay with that surface through
drag and release. Native controls keep their own clicks. The focused stage
accepts a secondary click or Control-click as a context request. A right
click on a Settings switch leaves the switch unchanged.

The LaTeX conversion submenu belongs to the editor context menu. Hover
or Right opens it without changing the source. Crossing the parent on a
diagonal toward a child keeps that path open. Leaving the branch, pressing
Left or Escape retires the child. A release requires its own matching press.
Focus loss, document replacement or resize discards both menus. Choosing
a destination runs the same checked equation edit as the keyboard command.

Opening a modal form cancels gestures and menus on the windows behind it.
After closing it, the shell remembers the host clock at dismissal. Each
stage drops pending input through that instant, including shortcuts and
the accompanying text and IME payloads. Focus, resize and full-screen
notifications still update the owning stage. Fresh input follows the
ordinary route. A dropdown leaves this cutoff unchanged.

### Blood Settings navigation and drafts

Search keeps a preference key independent of the visible category and
scroll position. Return moves focus to that key. Its transient highlight
expires once, only for the latest selection in that window. Section
changes cancel the highlight. Help has a separate query. The comment
editor retains an invalid draft across unrelated updates. It applies
all six markers together and follows a changed set from another window.

Settings owns its JSON text and Find field until close. Form navigation
parks the draft. A different applied profile makes an edited draft stale.
Reload reads the current workspace, including recently opened paths.
A save request carries the screen's increasing serial. The workspace
claims the pending draft, checks the previous profile and validates it
before installing it. Only the matching reply after the profile write
can mark the draft saved. A failed write keeps a retryable in-session copy.

Typst syntax is a page of Settings. Its selected appearance and role
have one active state at a time. Inspect holds no draft. Edit holds one
property, its prior value and the field being edited. Reset holds the
selected appearance's style map until confirmation. A property change
checks the previous value for that appearance, role and key, preserving
unrelated changes. Reset checks the whole role or map it would clear.
Changing the role or appearance, leaving the page or closing Settings
drops uncommitted input. The main editor continues receiving events.
Only committed style changes invalidate its normal and pinned text.

The Text highlights page edits one ordered list shared by both appearances.
Switching the sample between Light and Dark retains a draft. Changing the
selected rule or leaving the page discards it. Add, property edits, disable,
remove and restore all use the ordered list the user saw. A changed list
cancels any draft, confirmation, menu or pressed control and clamps the
selection. An unrelated update leaves the draft intact. A repeated action
against an old list cannot edit a new occupant of the same position.
An empty list stays empty until Add or a confirmed restore.

Settings creates its searchable font menu on demand. The selected family
changes one preview slot in the Settings host. A commit must match the
current menu row and choice. Escape, focus loss, refresh and resize abandon
the preview. Applying the preference saves the family, file and collection
index together. Each host rebinds only changed face groups. A source face
change discards wrapped lines and measured positions. Scroll retains the
shaped text positions shared by visible and pinned lines.

### Blood diagnostic presets

Settings derives each label from the checker’s active rules. A custom
configuration has no selected preset. An unchanged selection is inert.
A change starts from the latest preferences and updates only the
diagnostic fields for that provider. LTeX+ replaces enabled and disabled
rule maps and the picky rule switch. Its dictionaries, language, other
additional rules and executable survive both directions. The settings write and restart
follow the ordinary checker change path. The provider’s activation stays independent.

The combined level compares the actual filters for five providers. A
mixed result shows Custom. Tinymist owns its lint switch and timing.
TexLab owns diagnostic patterns and ignored codes. Badness owns its own
ignored codes. System TeX and Tectonic share the underfull box filter.
All changes use one settings copy and one commit. A malformed parent
rejects the whole draft. Filter-only changes keep valid build results.
Each affected language service drops its old request identities before
resynchronization.

### Blood shortcuts and key recording

The settings form or a help link can start one recording owned by the
action ID. Invalid combinations keep the recorder active. Cancellation,
loss of focus, closing or a form replacement drops the recording. A
valid key submits one change and returns to the same form. While a
recording is active, source editing and form shortcuts stay inactive.

Explicit assignments precede defaults. A shortcut can be reused between
Quick Fix and the math and bracket submenus. Other scopes overlap both.
Assignment clears all conflicting saved owners, including hidden ones.
The quick key chooser swaps with the visible owner within that scope.
Menu labels and key dispatch share the resolved bindings. A submenu
change gets a fresh ticket. Dialog accept, back and cancel never enter
the application command list.

### Blood offline tool reference

The Settings window owns a guide page and keeps its underlying command
draft or form. Opening a compiled example page cancels outstanding pointer
presses and leaves the draft, document selection and preferences alone.
Only the guide accepts keys, text or pointer events until it closes.
A tool change replaces example focus and the scroll extent together.
Width changes rebuild the wrapped lines. Copy uses the original text even
when the page displays formatted JSON. External links must be in the
catalog and remain disabled in isolated sessions. Returning to a draft
preserves any intervening stale notification from a different window.

### Blood tool commands

A command draft belongs to one Settings window and one preference key.
The baseline is that key’s complete value, including extension fields.
Refresh updates a clean draft. A change to the same key makes an edited
draft stale until reload. Other keys, including siblings under TeX, are
merged from the current preferences. Leaving the page drops the draft.

The editor validates literal arguments locally. Apply requests a unique
receipt from the same per-window sequence as JSON saves. The workspace
reads only a matching pending draft, compares the baseline, checks the
candidate and paths, then installs and flushes once. A failed path check
keeps the draft editable. A failed flush reports that only the session
changed. Editing again, closing the window or replacing the page retires
the request. Late or repeated receipts cannot affect another editor.
Resigning, scrolling, resizing and typing cancel a held button.

An explicit compiler directory survives a switch to a private mirror
for unsaved includes. In that case only the input and root move. Cache
protection follows TeX builds even when the user renames the executable.

### Blood Tinymist template inputs

Profile loading and Settings validate literal template inputs before
starting a language server. Initialization and changes to automatic
compilation rebuild the normalized argument list, followed by the current
entry. Editing the configuration restarts the server and advances the
build settings generation. The private text index uses these same template
inputs for the retained Tinymist edition. Its server, generation and
document revisions must still match when the index arrives. The PDFium
preview and explicit export keep their own compiler arguments.

### Blood Typst package browser

Each browser belongs to its document window and can outlive a tab change.
Opening or refreshing starts a new generation with independent local and
registry subprocesses. Only the first completion for each live ticket can
consume its payload. Each feed retains its last good index separately from
its reading, ready or failed state. A matching result rebuilds the list
without clearing the search or filter and invalidates any held pointer.
Returning to Settings, replacing the page or closing either host retires
the generation and cancels outstanding workers.

The removal page owns the selected package ID, version, root, path and
directory and manifest stamps. Only a new confirmation in the same live
generation can act on that copy. The app rechecks the manifest and identity
before moving the folder. Escape, focus loss and refresh abandon confirmation.
A successful or refused move starts a new scan. The isolated driver confines
moves to its private profile.

### Blood named viewport captures

A named capture is an isolated session with autosave off. The CLI checks
the scene name before opening a host. A source path supplies the real
document. An omitted path selects the in-memory example for the scene.
The session waits for a painted preview or a bounded fallback timer.
The tooltip scenes wait for a current entry error or a synchronized
Tinymist document. Each requests the keyboard card once and checks the
rendered content and kind before capture. The next step resets that
request with the window. Menus use the current frame's controls. The TeX conversion flyout follows
the same pointer path as a hover. The renderer checks the menu identity,
sticky rows, detached paper, table or Settings pane requested before
writing a PNG. A missing target fails the request. Interactive driver
snapshots simply capture their current host without setting up a scene.

The launch parser validates the full request queue, themes and targets
before opening a window. Each step starts from the saved base colors in
its own workspace. The deadline and painted events must come from this
window. Closing a step releases its jobs, timers and host before the next
workspace opens. The final workspace stays interactive unless the caller
asked for exit. The driver cannot run a second startup queue. Launch
color overrides stay out of the saved profile until the user changes the
corresponding preference.

The icon sheet owns a separate offscreen Blood surface for a single
capture. It inherits the active palette and capture policy. All four
bundled icon sizes must decode before capture. Closing the surface releases
the textures on success or failure, leaving the editor's geometry intact.

A capture reserves a private staging file in the selected directory. The
renderer writes only the requested viewport. Publication checks the PNG
signature, ownership and link count. A timestamped capture uses exclusive
rename. On a name collision it retries publication up to 32 times with
fresh serial numbers, preserving both the staged frame and the existing
file. Latest mode can replace a previous PNG only within the separate
Blood gallery. Failure releases the reservation and removes the staging file.

Settings explanations start with a row and its current rectangle. A new
hover receives a serial from the window. Only the matching delayed reply
with the same row under the pointer may display a card. Scrolling, changing
section, typing, pressing, resizing and losing focus invalidate hover.
The card adds no hit targets, so controls keep their original positions
and input behavior.

### Blood character checks

Unicode and bibliography scans have independent timers, process tickets
and document revisions. A timer must match the waiting ticket to launch.
Only the running ticket on the same active revision can publish. Edits,
closing a tab, toggling the setting and leaving the workspace cancel the
old work. A late or duplicate reply cannot clear another scan. Unicode
checks skip ASCII source and cap worker input at 16 MiB and findings at
1,000. Each item addresses a single UTF-8 scalar. The painter marks the
same span even if its advance is zero. The spelling dictionary and the
grammar providers do not own these rows.

### Blood TeX build diagnostics

A successful PDF build or export must pass the same ticket, document and
project input checks as the preview before it can publish diagnostics.
Read the final TeX log once, falling back to the process output when a
driver omits the log, and merge bibliography diagnostics. Inspect up to
4 MiB of TeX log and retain at most 256 distinct notices per report.
A warning may be navigable only when the path matches an open TeX source
inside the build root and the line exists. The source and the target
must both still own their revisions. Editing or retiring either drops
their affected rows, including hidden rows. Unresolved and global rows
carry display text only. A new result replaces the previous diagnostics
for that entry. TexLab, Badness and the bibliography checker remain
independent.

A failed TeX job that has exhausted recovery keeps its raw transcript.
File and line records go through the same ownership and path checks.
For an undefined control sequence the matching context excerpt or a
single unambiguous command supplies the exact range. Uncertain locations
keep their line range. Opening a label checks the issue identity again.

The underfull setting moves rows between the panel and a retained list.
Revealing a row assigns a new action ID after checking both revisions.
This setting alone leaves service, build and PDF identities unchanged.
The most recent compiler transcript is independent of filtering and
addressed by build token. A clean build clears it.

### Blood inline errors

Each open document indexes display spans by diagnostic ID. Each edit,
including undo and redo, maps the previous revision's spans through the
same UTF-8 patch as the history. A mismatched revision invalidates these
coordinates. A fold temporarily hides covered spans without removing them.
A provider replacement, even an empty one, retires only its own IDs.
Typst compiler and Tinymist reports share a replacement boundary because
their findings can merge. Closing a document retires its index.

Each source revision arrives with its own projected underlines and captions.
Independent annotation updates must match both owner and revision. A waiting
span has no action. External findings can explain a failure without claiming
a target in this file. A crowded final visual row reserves room for its
caption when wrapping is enabled. It never adds selectable bytes. An
unwrapped line can reveal the message by panning to the end. If it cannot
fit, a gutter marker keeps the problem visible.

### Blood Typst compiler diagnostics

An accepted live build or export can replace the diagnostics for its
entry revision. Typst names that entry by standard input or by a path
relative to the compiler's working directory. Convert one-based lines
and zero-based Unicode scalar columns to byte spans, then undo the
miTeX projection. An insertion at the end of a nonempty line points
to the last character. An imported file or invalid position never
selects the entry. An edit or owner departure disables the old link.

The failure owns the original output lines and a set of indices already
linked to editor findings. The CLI retains every line. Problems counts
and displays the linked rows once and keeps unplaced errors as plain
text. Matching severity, byte offset, message and document key merge a
Tinymist finding with a compiler finding in either arrival order. Keep
any extra hints on the compiler row for the hover card. A new successful
build clears the previous failure and updates the entry's warnings.
Warnings leave PDF receipts and build success intact.

### Blood field editing

A window's responder identifies the owning pane and the input within
that pane. The preview window owns its own responder. Sidebar search
carries a section and panel search carries Problems or Activity even
during a temporary handoff. A departed pane cannot receive edits on
restoration. Blur, modal entry or a transfer to another responder ends
marked text, a typing group and a pending Vim pane chord.

The editor and fields use Blood UI's editing keys. Command moves between
visible row edges, whereas Option with Up or Down crosses logical
paragraphs. A trailing caret at a soft wrap shares a byte offset with the
next row's leading caret. Its side and desired horizontal position belong
to the live text view. A matching selection echo preserves direction.
A different selection or revision resets the vertical goal. Control-K and
Control-Y share a private cut buffer in that view. Switching documents or
resetting a field discards that buffer without using the system clipboard.

The focused field owns its selection, committed text and undo history.
Keyboard chords and Edit commands go to the open menu, then the active
field, before the source can receive them. An unavailable Undo or Redo
inside a field is consumed there. Escape returns ownership to the parent.
Selecting another document discards both Find field histories. A new
search or reset starts a new draft. Text retained by the workspace can
populate a draft without restoring the prior owner's history.

The Blood UI document stores verbatim text, including tabs and line
breaks. Each retained change has matching before and after selections.
A fresh edit drops redo and evicted edits lose their selections as well.
Contiguous typed Find input groups within 750 ms. Explicit selection,
pastes and multi-character commits end a group. Merge drafts keep their
existing larger review history instead of recording a second one.

Each stage publishes a single IME location from the presented frame.
An active dropdown supersedes the underlying pane. A read-only overlay
hides the candidate anchor. Geometry comes from the same clipped field
as the selection highlights and hit test, including after resizing.
`FieldPointer<Key>` stores a typed owner with the revision, original
selection unit and last pointer position. An editor uses its document
and responder, while a dropdown uses its menu ticket. A new owner or an
interrupted gesture cannot consume the old release.

Settings identifies the preferences filter, parked Help query, JSON
editor and Find, package search, comment markers, Markdown preamble,
syntax drafts and tool fields with `SettingsField`. Pressing in an existing
field moves its selection without recreating its document. A parked
summary can show the start of the text with a measured ellipsis while
retaining its selection and history. Resizing, losing focus, changing
the destination or typing cancels a pending drag. The window that
received the field key owns both clipboard phases. Drive windows keep
their clipboard private throughout.

Multiline fields retain a wrap map keyed by the document revision, font
and column count. Only visible rows keep shaped glyph positions. Text
changes retire the old map. Marked text invalidates the projected lines
without entering undo history. A selection spans source byte offsets
even when it crosses a wrap, a line ending or a multibyte grapheme.
Vertical motion retains the desired horizontal position through short
rows. The last pointer event supplies both coordinates, including a
release with no intervening move. The host receives UTF-16 ranges and
a caret clipped to the same visible area as the text.

### Blood directional text and source composition

`CodeView` separates the editable source, a working comparison and a
read-only original. The first two carry their caret mode. The original
can receive a selection and focus. The renderer shapes directional source
rows and proportional fonts using Blood's host caret map. Color changes
within the same typeface keep their paragraph order. `ui.tokens`
resolves the ordering of grapheme runs, so one logical selection can
produce separate highlights. Source hints and tabs keep their own widths.
Only visible and sticky rows retain these measurements. A fixed-width
unwrapped row longer than 64 KiB retains the normal cell grid.

A source mark holds the original selection, proposed text and clause.
Its projection is keyed to the displayed row, tab size and font metrics.
A short single-row proposal appears in place. A selection across rows
or a source row longer than 4096 bytes uses a separate composition line.
Neither path edits the document. A commit replaces the selection through
the normal text path. Escape, selection movement, document departure and
focus loss clear the mark. When the next text responder is also active,
the stage discards any remaining host preedit before binding its cursor.
`tests/directional.py` compares pixels across mixed selections, checks
clicks at the reported caret, and exercises resize, dismissal, commit
and undo with both preview renderers.

### Blood preview controls

The viewer owns its query, page entry, outline and history. `ViewerLayout`
fits the visible pane. A tall pane shows the heading and both input rows.
Shorter panes drop the heading, then show just the row selected by
`PreviewFocus`. The other field retains its committed text. Tab switches
rows even in this last layout. Disabling a control removes its hit region.

The asset, pinned document and detached preview use separate input owners.
Docking and detaching transfer the visible document and its selected
field. They cancel any active press and composition on the old stage.
Changing the preview document removes the query, menu and pointer press,
then focuses the canvas before the new document can receive input.
Refreshing pixels for the same document retains its search and outline.
`tests/preview_fields.py` exercises both hosts across these transitions.

### Blood source search

Find uses Closed, Query and Replace modes. A separate scan is empty,
waiting, ready or failed. Only a ready scan has ranges, the template
that produced their expansions and a selected index. Moving the source
selection drops the index unless it spans a match. A result count alone
allows navigation and Replace All. Replace needs an exact selection.

Editing invalidates both old highlights and the old count. The 140 ms
refresh carries its own ticket and document key. A newer edit replaces
the timer. Closing, navigation or a synchronous lookup retires the wake.
A callback must match the active owner, revision and ticket before it can
consume the request, so a repeated event cannot disturb a new scan.

Match ranges and the current index belong to the document revision,
query and options. Editing the replacement field retains that selection.
A disclosure change retains both drafts, the selected match and the
query options. Collapsing Replace moves its responder to Find. Idle,
missing, failed and counted results publish distinct feedback. Pointer
presses capture the document, field, revision and fixed end or word.
Selection stops at release. Keyboard input, blur, navigation or a new
document cancels an unfinished gesture.

The text viewport reuses grapheme stops across selection and resize.
A change of text, face, point size, host, composition or measurement
window replaces the line. The presentation maps visible break and tab
markers to their original byte ranges. Marked text replaces the selection
only for display. The IME gets that selection in UTF-16 and the clause
position in window points. A clear immediately before commit still ends
the previous typing group. Cancelling a composition leaves the committed
query and source matches intact.

The cached expansion records the template that produced it. Replace
expands captures again if that template has changed and only applies
results for the current revision and template. Returning to an empty
draft updates the replacement just like typing a new one. Switching tabs
discards the prior match ranges and keeps the user's search controls.

### Blood workspace fonts

A Typst or Markdown workspace owns one font discovery job. An empty
inventory starts a bounded worker. Refresh retains the installed faces
and their generation while the worker runs. Only a matching root and
request can consume its first result. Departure cancels the worker. A
failed refresh keeps the last good inventory. An identical result leaves
preview work, PDF receipts and menu identities intact. A changed file
stamp, face or search path advances the generation and restarts Tinymist.

Automatic preview waits for discovery. Explicit export can reserve its
private output while waiting for that request. Its source, other document
revisions, workspace and settings must still match before the compiler
starts. A cancelled or superseded export cannot consume another request's
result. Only running compilers accept process completions.

A project font menu choice carries the inventory generation and face
index. The document selector additionally checks its original revision
and literal range. Only families selected by path reach the interface as
temporary face lists. The profile retains the existing family, path,
index and weight fields. A file at the same path can be replaced without
changing those preferences.

### Blood input and retained source rows

The focused window owns one caret timer. The target identifies its host,
window part, group, document, responder, revision and insertion position.
Motion or typing in the same field restarts the visible interval using the
pending alarm. A different owner gets a new ticket. A selection, preedit,
offscreen caret, loss of focus or disabled preference retires the alarm.
Each accepted tick paints the existing sheets with only the insertion mark
changed. It leaves the IME range, input geometry and pane layout intact.
After a minute at the same position the caret rests visibly with no timer.
See `blood/caret.blood` and `blood/tests/caret_resize.py`.

Editor input from an unfolded source carries a validated byte span.
Host and projected inputs use UTF-16. A forward or backward erase to
a computed boundary records the original caret before editing. An
explicit selection retains both ends. Repeated deletes can therefore
amend the same unbranched history node until the ordinary typing timeout,
selection change, owner change or a different history operation.

Internal selection messages use UTF-8 byte offsets in the displayed
source. Folded views project the span before sending it and convert
page movement back to source bytes before navigation. External UTF-16
selections locate a visual row by its display origin, then validate the
offset within the row. Unwrapped views without rows use the full source.
Both paths reject split surrogate pairs. Syntax coloring stores absolute
origins per 128-byte page in mixed text and relative offsets only for
non-ASCII pages.

Direct edits compare only the affected part of the splice, extending
the common prefix and suffix for repeated text. Mirrored fields and
whole replacements derive the patch from the complete documents.
After linked fields resolve, the history patch supplies a splice against
the preceding document key. Text installation updates the line, character
and lone CR counts, and remembers the row at the end of the edit. Moving
the caret counts newlines from the closest known boundary. The same key
records whether Typst navigation targets are possible. Check both sides
of the splice for a split marker and search the full text only if the
last known match may have disappeared. A different key or source
representation requires new counts. Save As, rename and remote detach
rebind them once and clear the previous service edit. Adjacent undo and redo use
the stored patch in the appropriate direction. A jump across branches
uses the overall difference if needed, or replaces the snapshot.

Each language server negotiates sync independently. A server requesting
incremental sync can receive a UTF-16 range in the old source and the
inserted text from the current revision. The open path, owner and exact
base revision must match. Reopening sends the complete document. Skipped
revisions, lone CRs, transformed miTeX sources and full-sync servers get
complete replacements. CRLF documents can use ranges unless either end
of the splice splits a CRLF in the previous or current source. A subsequent
contiguous safe edit can resume range updates. No additional document copy
lives in the change record.

miTeX eligibility uses the conversion scanner with checkpoints at safe
top-level newlines. Each part records its length, validity, imported
names and uses. An edit within one part may reuse the others only if
the version and base key match and scanning reaches the expected end.
Losing a boundary or crossing one rebuilds the parts. Actual conversion
always reads the full source.

Local rewrap verifies a common prefix and suffix and matches all inline
hint cell widths and positions outside the changed logical lines. Only
those lines need remeasurement. Each remaining row moves once, with its
byte, logical line and UTF-16 origins adjusted together. A changed font,
gutter width, comparison, fold or unsafe edit falls back to full layout.
Each area bounds embedded example discovery by the last possible marker
in its current language. A verified edit shifts a later bound, checks
the complete changed lines or searches for the previous marker if the
last one disappeared. Parsing still sees multiline arguments beyond the
bound. For fences alone, edits that cannot change the lexical context
shift later spans and keep the current payload. Islands, a language
change or an ambiguous edit force rediscovery. A plain word edit beside
math can shift pinned headers and orphan spans immediately, including
delimiters to its right on the same line.

After an edit, style the visible rows and include a nearby pinned heading
if it fits within eight rows and 2,048 bytes. During scrolling, a plain
Typst or TeX view can include up to eight extra rows and 2,048 bytes per
side. Reuse the previous runs for newly pinned headings only when they
cover every header and any selection-dependent styling still applies.
The CLI reports the visible folds, bracket match and orphan spans even
when the styled region extends past the viewport. Text changes discard
that region. Folded and comparison views use their own exact ranges.

Language service writes keep the original UTF-8 byte length and copy the
framed packet into the same serial writer before returning to Blood.

On sources of at least 128 KiB an edit that invalidates a whole-file
sticky or orphan index can retain untouched headers and spans. Only
verified local changes qualify. Header ancestry is reconstructed from
surviving folds. Overlapping orphan spans leave immediately. The window
cancels its syntax request on a new revision or owner. An 85 ms quiet
tick matching the serial, owner and pane demand retires provisional
indexes and requests a fresh render. Embedded syntax and folded views
take their existing projection paths. Repeated and late ticks are inert.

### Blood action effects

The editor defaults to enabled when no switch has been saved. Missing
action rows take a style from the action type. Stored rows keep their
particle selection, including an explicit null. An action can request
an edit burst or feedback. Cursor trails follow the caret by default.
Pointer and Both modes accept movement over the editor and coalesce
samples between frames. The action name is serialized for preferences
and CLI reports.

An accepted edit posts one impulse only if its document still owns the
active revision and that revision changed. Copy posts on successful
selection transfer. The receiving screen filters by owner and master
switch, queues at most 64 impulses and retains at most 256 live particles.
The screen moves from Ready to Input on an editor change or caret move
with enabled work. Input draws the newest source and caret using the
last particle layer, displacement and refraction field only if the owner,
viewport, gutter, sticky boundary, scale and scroll still match. The
caret guard moves immediately. Once the host submits that frame it samples
the new caret, consumes the pending impulses and enters AwaitMotion.
Incidental repaints retain the same layer until a motion tick or private
manual step. The host checks the native event queue before a tick. Two
inputs within 26 ms allow one tick in the next 16.67 ms to enter Buffered
and prepare the overlay for the next input frame. Without another key
the next tick must present. New input can supersede either phase.

The cursor sampler ignores scrolling, reflow, repeated caret positions and
large jumps. Changing trails retires the old trail independently. Switching
documents, losing focus or disabling effects drops pending and live work.
The Settings demo has its own pool and never sends document edits.
A row preview replaces the previous sample, even with effects disabled.
Closing the pane or scrolling the sample out of view retires the demo.

Each editor or Settings host can own one water tile. Wake deposits a
directional pressure stroke. Ripple deposits radial impulses at least
62 ms apart. Fixed 120 Hz steps evolve the free surface with a six-step
catch-up limit. A move of the tile copies only overlapping cells, keeping
the field fixed in editor coordinates. The rendered pane, caret, sticky
headers and gutter bound refraction. The last impulse expires after
920 ms. Cancellation or expiration detaches the native Metal hook before
its host or data is released. No window shares mutable waves with another.
The immutable shader pipeline warms in the background when the editor has
a water effect enabled or the Effects controls first appear. Opening the
picker can then reuse the pipeline even when no water style is selected.
Changing a sample clears the wave and retains the pipeline request. The
render callback reads a snapshot and the command buffer retains its own
upload. Only isolated drive windows support a manual effect clock, which
advances the same code in bounded steps and suppresses timer requests.

Tab motion, reveal cues, the document and Settings share one one-shot timer
per window. An idle clock schedules a new serial only while a consumer is
live. A tick matching the scheduled serial begins the drawing phase. Every
other tick is inert. The next request accounts for the elapsed render time,
skips missed frames and leaves at least four milliseconds before the next
tick. When only particles or waves change, the host adds transient GPU
primitives and the current height plane to the clean encoded scene.
It restores the retained buffers immediately after submission. Shake
redraws the moving layer. An invalidated layout, pending input or
another animation takes the normal draw path. The final frame retires
the timer. Only isolated sessions collect
render intervals, capped at 256 samples per continuous burst. A separate
opt-in drive meter stores at most 128 input durations and first-frame
flags. It drops its samples on owner change or explicit stop.

### Blood layout preferences

The window holds its split fraction and an optional absolute preview edge.
On entering independent mode the first visible split supplies that edge.
Only a preview divider drag changes it. Hiding a pane suspends placement.
A narrow frame clamps the visible edge, preserving the requested position
for wider frames. Linked mode drops the edge and resumes from the last
visible fraction. Toolbar grouping and label fallback use the width of
each requested strip and never write preferences.

### Blood Explorer presses

A header press retains the displayed identity order. An entry press owns
the project and path. Moving five points promotes a press to a drag.
Release consumes the press once. Escape, focus loss, resize, a changed
project or an invalid destination cancel it without activating the row.
A reorder may change only the exact order from which it began. Settings
uses the same check. File drops validate both paths in the current local
workspace and use the existing move path, including destination conflicts
and open document rebinding. Linked projects keep their explicit move flow.

### Blood Explorer filtering and layout

An empty local folder and a document each retain a ShelfLayout with
expanded sections, the section to restore after maximizing, dividers and
scroll offsets. Entering either view cancels outstanding presses and
returns focus from hidden shelves. The folder initially exposes Files
and Git. A palette request can reveal an additional section. The saved
section order belongs to the profile. Changing roots clears both scroll
positions and discards the folder's proposed manuscript.

The Open shortcut on the folder view uses the accepted Files tree. An
incomplete tree or competing main files suppress the action. A top-level
main.typ or main.tex takes precedence over other source names. Otherwise
there must be one Typst or TeX file at that level. Refresh replaces the
proposal, and a click must still own the same direct child at release.

The Git header takes the outgoing count from the same accepted branch
review as the rows. A positive count keeps the Push action visible even
when collapsed. Returning to zero restores the compact controls. The
button uses the usual push confirmation and repository checks.

An accepted Git review supplies both the changed-file rows and a separate
index for Files. A changed status replaces the index, including removals.
Section-only updates keep it. Workspace departure clears both. The tree
covers changes past the display limit of 500 rows per group and only
marks ancestors in the open workspace. A document initially reserves up
to eight Git rows for changes. In automatic layout a short list lends
unused height to clipped lists in their visible order. The allocation
uses unfiltered row counts to keep searches stable. A focused Git message
reserves its wrapped text up to four lines plus the submit action. With
no open document, Git can also fit recent history up to its equal share
of the available space. Manual weights take precedence.

The first Git file click opens a menu immediately. The inline menu owns
the first click and may capture a second press on the same path and
generation. Releasing elsewhere cancels. A successful double-click submits
the menu’s Compare action with the original ticket. A secondary click
opens the same choices without starting a double-click. Keyboard input,
scrolling or dismissal cancels the gesture.

Each section owns a query, matched rows, keyboard selection and a viewport
size. Changing a query rebuilds its results and returns it to the top.
A Files query first filters the current tree, then starts one name scan
for the project. The scan request stays live across typing. Only the
matching job token, root and UI request number can install a catalog.
Enter acts on the current results. A late response cannot activate a row.
Clearing Files, refreshing or leaving cancels the old scan. Failure keeps
the visible tree usable and refresh starts a new request.

Scrolling skips rows up to the last full page. The filter stays above the
moving list. A divider press records the measured sections and their
weights. Motion transfers space between its adjacent open identities.
Cancellation restores the weights from the press. Maximizing and
reordering leave the per-section weights alone. A shared divider strip
sits outside the clipped section body. A row intersecting the bottom edge
keeps its regular baseline and only its visible part accepts clicks. Paging
still counts whole rows so the last row can scroll fully into view.

### Preview-only reading in Blood

Editing has no deadline. The screen reports actual source and preview
placement, excluding detached previews and comparisons. Once the source
is hidden and edits have settled, Waiting holds a single one-hour timer
and the active document revision, preview revision and renderer. A change
of owner or visibility cancels the timer. Expiry checks the ticket, owner
and screen again before dropping hidden source layout and editor services.
Duplicate and late events have no effect.

Reading keeps published findings, preview work, open document watches
and terminal sessions. Interactive previews keep Tinymist. Changing the
owner, revealing the source or disabling the setting returns to Editing,
checks the disk and restarts services from the current document. Any new
qualifying preview starts its own full hour. Window focus parking runs
independently.
## Blood service status

Opening Service status resolves the current editor and preview owners
separately. Each snapshot has a serial number. Reading command paths and
the built-in version pins does not start a helper. The launcher returns
the executable path and its origin together. Only the bundled route gets
the pinned executable version, even if an environment override names the
same file. Explicit refresh,
changing owners and preference edits rebuild the snapshot only while the
page is present. An automatic update leaves the active guide, focus,
scroll position and capture receipts in place. Leaving the page drops the
snapshot. Only requested app surfaces are captured, and only paths from
the latest attempt can be copied. A partial save reports its actual count.
### Activity memory snapshot

Each window's Activity list starts with no sample. The Memory button
captures one process tree for the entire app. Refresh replaces the visible
snapshot. Closing the row, leaving the panel and closing the window discard
it. Filtering, resizing, service replies, reading a snapshot and independent
CLI samples keep the original values and timestamp. There is no timer.

A tool's feature travels with the launch request. Descendants inherit it
through custom scripts, and unassigned children such as terminal commands
appear under Other. macOS supplies the physical footprint for the editor
and up to 127 children. The sampler rejects duplicate or reparented children
and marks inaccessible or truncated results as partial. The UI receives only
feature tags and byte counts. A failed sample remains refreshable.

## Blood Settings destinations and downloaded files

Search resolves a stable destination ID or displayed label to a row key.
A direct reveal clears any old query, selects the category and requests
a transient highlight. Following a search result keeps the query for
Cmd-F. Neither path runs a toggle or edits a command. The dedicated
service links open the inspector. In private sessions a tested reference
link reaches the URL validator and returns a receipt without activating
a browser.

The resources page starts one cancellable inventory scan on entry. A new
scan or departure cancels the previous token. Only its page epoch may
admit one completion. The page keeps a tentative selection locally until
confirmation. Blur, Escape, refresh, provider changes and leaving the
page discard that selection. A failed scan can be retried.

A confirmed move resolves a name against the retained inventory and
checks provider state again. The asynchronous file operation locks the
installation, rechecks its identity, file stamps and active pointer, then
moves only that generation or executable to Trash. Links within the Java
runtime count as links. The file operation never traverses their targets.
Active server processes keep a shared lease on the generation. Once the
move starts the workspace owns it through completion even if Settings
closes. Only the move token can publish a receipt. A visible page rescans,
otherwise the workspace reports the outcome. Isolated sessions move files
only inside their disposable profile.

## Blood EditLens

`LensInstall` owns one explicit download token per window. The installer
checks the Pangram grant and public Llama sources, acquires the private
folder exclusively, and publishes a ready marker only after verifying the
weights against pinned hashes and checking the classifier dimensions.
Progress is monotone for the active installation token and updates the
matching page without resetting removal confirmations or scroll position.
Cancellation retires the token. Partial files can be retried or removed.
Closing Settings discards its inventory epoch while the installation can
finish. A completion refreshes only the active inventory.

`LensPhase` starts off. First use may enter setup. Enabled source enters
waiting, prose extraction, scoring and ready. A document key and a fresh
ticket identify each pass, including repeated requests against the same text.
An edit or change of document cancels the timer, extractor or outstanding
score request, and drops the old spans. The resident service has its own
process token. A reply must match that token, the scoring ticket and the
current document revision. The worker replaces queued requests during
inference and caches up to 1,024 content digests and scores. Each accepted
passage maps through literal prose runs and the fold projection.
Errors and deadlines end the pass. Toggling off and on starts a fresh one.

Hiding the overlay keeps the loaded worker. Closing its window retires the
process. Confirmed model removal stops the local worker before the existing
file operation takes an exclusive lease. A worker in another window can
still veto removal. Cached tool removal restricts the root, digest folder,
file name and file stamp, leaving other entries and sealed archives intact.

### Commands in Blood

Each chooser owns a menu job with a unique ticket, document revision,
selection, workspace, active Overleaf worker and connection epoch. The
surface returns a single accepted value or cancels. A disabled result
stays open with its explanation. Only enabled values are admitted by
the workspace. A stale ticket cannot consume another job. A change of
focus, tab, revision or selection invalidates the old context. A new
bracket-size chooser takes a new ticket after its parent has retired.

An explicit Files click or keyboard selection records the path. File
actions recheck the selected path, canonical workspace membership, item
type, file stamp or directory identity, and remote generation. A mismatch
requires the user to reopen Commands. Document actions recheck source
access. Individual TeX corrections carry the chosen rule on the existing
fix request through completion, including when Badness is asynchronous.
Only corrections for that rule join the edit. Cancelling or changing the
owning revision drops the result.

### Removing a persistent Overleaf link in Blood

After explicit confirmation, the active worker receives a unique ticket,
project URL, epoch, generation and tree identity. Temporary copies, dirty
tabs, pending updates and unresolved conflicts block removal. While the
job runs, the window suspends project edits and session writes. With its
existing lease the worker rechecks the project descriptor, session and
tree, archives the journals before the marker and reverses completed
moves if a rename fails. An error keeps the project linked. Success ends
the worker and records the detached folder only for the matching window,
worker and ticket. A later confirmed connection clears that exclusion.
Local source, remote files and the unrelated browser profile stay intact.
### Blood two-way Overleaf comparison

A first link for a populated folder starts a private download. The editor
retains the original workspace and gives the review one window and worker
identity. The worker retains the destination directory without modifying
it. Fetching becomes a review only after the browser has acknowledged the
listing and all downloads. The plan owns a ticket, connection epoch, tree
generation, sorted paths, types and hashes on both sides, including matching
files. Text previews are bounded and apply only to the same ticket and row.
A cancel during fetching or review retires the worker and its temporary copy.

Acceptance moves the dialog to Writing, disables repeated actions and checks
all decisions and both listings again. Publication takes a second lease,
stages copies on the destination volume, backs up displaced files and installs
the project marker last. A failure reverses completed moves and keeps recovery
material if reversal fails. A matching receipt transfers that worker and its
lease to the workspace. Further comparison commands have expired. Only the
live worker can then upload the approved local changes. A transport failure
after installation leaves a linked local copy for reconnection.

The local profile records permission for new additions against the project,
browser identity, directory and lease. A copied folder cannot authorize
itself. Each authorized writable connection owns a recursive event stream.
An event replaces any outstanding settling timer. The worker waits for idle
file and edit queues, then compares two snapshots of eligible additions.
Only matching samples of the same listing and generation can enter the
upload queue. Directory, marker, session, tree and file content are checked
at dispatch. Disconnect retires the stream, timer and staged samples.
Reconnecting starts a fresh scan. Remote deletions retained for recovery,
ignored paths, symlinks, generated output and private metadata stay local.
### Blood tab strip and preview ownership

Blood UI supplies the leading clearance for the window controls when
opening the editor. Full screen uses the compact inset. The title bar
keeps a document ID as its scroll anchor. A held press
remembers the exact offset within the tab. Movement beyond the click
threshold lifts the filename, icon, pin and close button as one face. The
moving edge must cross the center of the adjacent original slot. Displayed
positions never feed back into the drop decision. Neighboring tabs ease
toward the open space over 155 ms. Reversing direction starts from the
last displayed position. A release submits one reorder by owner and the
lifted tab settles into its new slot. Pressing a moving face holds it
under the pointer. The window's one-shot motion clock runs only while
a position is changing.

The edge timer belongs to the drag. Changing direction or taking a step
issues a new ticket. The lifted face stays visible after its original
slot scrolls away. A drop well outside the bar, resizing, Escape, losing
focus, opening another surface or changing the tab set cancels the drag
and its timer and restores the previous anchor. The workspace accepts
a reorder only while both owners exist and keeps the active source by
identity.

Each tab retains its owner, basename and path. The displayed title grows
by one parent directory at a time while other open files share that suffix,
including files outside the visible strip. Both editor layouts and their
tab lists use these titles. A narrow tab keeps the distinguishing ancestor
and filename, eliding intervening directories. If that ancestor is long,
the label preserves the part where sibling names diverge.

A secondary click on a tab title shows the Explorer actions without
activating the tab. The tab menu omits Open and keeps Open in New Window
when available. The header abbreviates the folder path for display.
The command retains the absolute path, tab owner and split group. Changing
the workspace, tab set, path, active editor, group layout or link state
dismisses the menu. The workspace rechecks ownership and membership before
acting. Outside the workspace only navigation, preview and copy actions
are available. Untitled tabs offer Save As instead of filesystem actions.

Tab titles share the editor’s hover delay and cancellation ticket. On expiry
the pointer must still hit that file’s title. The card displays the literal
filename and, for duplicates, its distinguishing directory suffix. It never
takes input or starts a language server request. Replacing, moving, closing
or renaming a tab, dragging, scrolling or leaving the title retires the card.

The tabbed Metal view opts out of automatic WindowServer movement
before any event arrives. Otherwise a direct press can reach Blood
while the whole window moves under the pointer. The native host sees
the interactive tab rectangles from Blood's
presentation pass, including close and pin. With no overlay view, the
Metal surface still owns those presses. Ownership is latched on the
initial press and survives a redraw that removes the hit region.
All three parts of a tab share a held press. A click must finish over the
same part of the same tab. After motion promotes the press to a drag,
returning to its origin can no longer select, pin, rename or close.
Release and focus loss clear it. Gaps and system buttons remain available
for window management. The hidden host test checks the actual title
rectangles before and after an unequal-width swap. The foreground mouse
journey also samples the live window frame during the drag, then reads
the persisted order, active file and preview owner from a disposable profile.

The preview waits for the first buildable document and retains that owner
across tab visits. Pinning selects a specific source. Follow active document
can select a tab without a preview. Closing or changing the type of a retained
source selects the first buildable survivor, or waits if none remain. Removing
one of several views of the same file keeps its owner.

After an action, including the completion of a deferred save and close, the
workspace compares the chosen preview owner and path with the target last
sent to the renderer. A change refreshes the preview even when the active
editor stayed on the same document. Losing the last target cancels pending
work and clears the pages. A reorder or a repeated selection of the same
preview leaves its target intact.

### Blood external document requests

The application owns Finder requests. Blood UI forwards a batch of local
file URLs. The first launch can deliver a batch before any editor exists,
so the host holds at most 256 pending paths until the first window binds.
The receiver drops duplicates within a batch and ignores remote URLs.
A window only transports the request. If that window has just closed, a
surviving window can take it. The desktop resolves each path again and
ignores a missing item. Only a lone, clean window with no workspace, pending
edit, save, menu or undo history can be reused. Each remaining item gets a
new window. An isolated driver uses its own batches and cannot take a live
Finder event. The window host probe, Foundation probe and external files
journey exercise the three boundaries.
### Blood drag destinations and imports

A window publishes its visible editor and Files rectangles to Blood UI.
Hover has a destination only while the window, tab, project and layout
generation match. Repeated movement within one region is silent. A menu,
modal, exit, resize or focus loss clears the highlight. The drag uses the
pasteboard supplied by the sender. The isolated command channel goes
through the same destination selection with its own paths.

A drop over source opens regular files as tabs. If a file requires decoding,
the choice owns the rest of that batch. Acceptance continues the batch and
dismissal or owner departure forgets it. A Files drop starts a separate
workspace copy job with a ticket, root, destination, connection and count.
The active tab may change during that job. A second drop on Files while
busy is declined. Escape or workspace departure cancels pending transfers.
A file already published stays in the target directory. A coordinator
serializes outside writes. The worker checks the directory identity, uses
an exclusive temporary file and installs only at a vacant name. Only a
matching receipt consumes the job and refreshes the tree. The hidden
window tests hold a real write lock while editing, cancelling, replacing a
destination folder and changing workspace.
### Explicit Overleaf imports in Blood

A drop into a persistent Overleaf working copy moves through inspection
and copying under separate tickets. The read-only inspector walks the
selected sources with the existing link exclusions and ignore rules,
returning relative names, sizes and fingerprints. It sends no document
contents to the UI. Cancellation terminates the inspector or cancels the
coordinated copy, according to the active phase. Binding a new project or
leaving the directory invalidates the job. Copying rechecks the selected
directory identity and file bytes, then publishes each completed tree
at a vacant name. The result names successful input indices only.

A fully linked folder keeps its existing new-file permission. In a regular
persistent mirror the worker can publish only the successful entries in
that drop. The local profile retains those entries outside the project,
keyed by folder identity, lease, account profile and project URL. Disconnect
drops the transport and retains the list. When resuming, a name already
claimed on the server is skipped and changed bytes remain local. An
acknowledgement advances only its matching entry. A new offline list or
completed item invalidates the ticket for **Keep imports local**, which
clears the pending list and preserves the files. The project cannot detach
mid-copy or lose an outstanding upload silently. The local browser journey
covers folder filtering, changed bytes after inspection, binary transfers,
worker restart, withdrawal, retry and a repeated reconnect.
### Blood delimiter colors and palette selection

The visible structure index supplies both the caret match and the complete
endpoints used for coloring. Each family counts its own depth. Unmatched
expression brackets never carry color into the next pair. JSON uses its
unquoted tokens for unfinished groups while the caret still requires a pair.
The painting pass preserves typography and leaves literal rules in charge
of explicit overrides. Switching colors off restores syntax foregrounds.

Orphans are independent of the rainbow setting. A whole-source pass
checks Typst and TeX delimiters through headings and emphasis, skips
literal examples and honors diagnostic comment controls. Each miTeX
island owns its own stack. Folding maps the original unmatched ranges
into the projection. Scrolling and rewrapping reuse the same index,
and ordinary prose edits can shift its untouched suffix. The final
foreground and underline use the error color while preserving weight
and any custom background. Pinned and scrolling rows share that pass.

Palette menus belong to their current Settings row. Replacing the row or
turning the feature off invalidates its menu. A selection writes the four
choices together and retains the other fields. Disabling colors keeps the
saved names for the next enable. Changing appearance rebuilds the samples
from the same swatches the editor uses.
### Blood terminal faces and captured panels

The console discovers installed symbol faces on first use. Each Metal
surface owns its four text faces and optional icon face. A resize binds
the saved choices on the replacement surface. A shell restart or terminal
switch retains the grid and binds the current surface before painting.
Custom terminal glyphs and line art stay ahead of font fallback.

A terminal capture provides bytes to the same pane through an isolated
fixture. It never starts a child shell. The drawing scene submits its two
strokes once, then waits for the current recognition generation. The
writing scene waits for the document's Unicode check. Each belongs to
one capture window and retires when that window closes. A preview scene
requires painted paper. The compile status retains that paper and the
next message clears the in-progress indicator.
### Blood source grammars

A screen loads its local grammar book once when a document, example or
documentation card needs it. Each text area owns its extension, resolved
entry, line states and context checkpoints. Extension lookup wins over
first-line detection. Changing either input can select a different entry
and discard the affected area's entire cache. Editing an existing entry
keeps only checkpoints with byte-identical prefixes. A shifted suffix row
requires both identical line bytes and the exact incoming stack, including
embedded language boundaries and captured delimiters.

The area is ready or seeking a preceding physical line. Seeking owns a
target and a cursor with its own stack. The visible text paints immediately.
Each continuation parses up to 192 lines and checks a 3.5 ms budget every
four lines. A window timer records a serial, document owner and separate
targets for both panes. Changing targets, switching documents, editing,
hiding a pane or closing the window invalidates or replaces the request.
A matching tick consumes its serial once. Only a finished lane invalidates
its visible styles. No pending work means no timer.

The most recent 128 sparse checkpoints are retained. Per-line and
per-viewport work limits bound matching. A line over 32 KiB or a failed
match restores the complete incoming stack and can paint plain. Tagged
payloads use at most 64 KiB each. A separate cache retains at most 32
entries and 2 MiB of estimated payload and token storage. Reuse checks
the language tag and full payload bytes. A quoted literal maps decoded
positions back to original document bytes before conversion to UTF-16.
Only grammar expressions are cached by the native matcher. It releases
borrowed input before each return.

A tooltip owns display text separately from the original payload. Source
excerpts keep the included file's language and every literal delimiter.
In prose, only paired runs open inline code. The grammar processes each
complete span or fenced block before splitting painted runs at visual
row boundaries. The card measures its own font runs once per font
generation and releases them on dismissal.

### Imported scheme ownership in Blood

The active screen owns its scheme and a bounded table of lexical paths.
The document and Git baseline share this immutable vocabulary while each
keeps its own parse state. Imported selectors index the terminal scope
and resolve any ordered ancestors or exclusions against the full path.
Foreground, background and font style each use the most specific applicable
rule. An explicit empty font style clears prior font flags. A background
matching the scheme paper stays transparent in the generic syntax layer.

An appearance or rule change, including one between schemes on the same
side of the light/dark pair, invalidates both panes' line caches, timers,
tooltip and tagged token cache before reusing any style IDs. Each window
can intern up to 32,768 paths. At the limit, additional scopes inherit
the parent style. Typst tags use the same scheme with per-property user
overrides applied last. Settings uses these defaults for drafts without
writing inherited values to the profile.

### Blood pane scrollbar gestures

Each stage publishes one typed list of tracks after layout. The Blood UI
host owns each macOS control and its page-repeat timer. Input carries a
ticket in the owning window's inbox. A change of document, workspace,
menu, geometry owner or window retires the old ticket. Repainting the
same target preserves its grip and an unchanged list skips publication.
Release, window deactivation and control removal stop tracking. The
dialog cut-off also applies to native scrollbar messages.

Each macOS scroller keeps its native hit area and accessibility node.
By default a position change wakes the grip. A single timer fades its
layer after 900 ms of inactivity. Hover and drag hold it open, and
retirement cancels both timers. Disabling auto-hide restores the layer
immediately. The Git overview uses the same geometry independently of
the fade. A precision wheel event carries its own position paired
with its delta in a single poll. The host admits the pair together and
combines adjacent compatible samples only. Changing window, position,
phase, modifiers, axis or direction begins a new delivery. A missing or
stale half cannot turn into a hover or a wheel at the previous position.

The offscreen driver uses the same point geometry and a local grip.
Fixed headers stay outside the scrolling clip. Rows at either edge use
the same crop for painting and clicks. A physical notch starts or retargets
a Blood `WheelEase` owned by the current document and viewport. The
motion clock stops at the destination or on a new caret action, thumb
drag, precision scroll, geometry change or departure. Trackpad momentum
and Reduce Motion go directly to the requested offset.

Undo History and the Git, saved version, disk conflict and Overleaf
comparisons store the viewport offset in points. A resize recomputes
the range and clamps the offset. Changing row height preserves the
relative location inside the first row. The Undo thumb belongs to one
document revision. The other thumbs belong to their review ticket,
selector or comparison file. A new owner discards late drags.

Lists that move one choice at a time accumulate wheel distance locally.
The list and its detail view keep separate remainders. A reversal,
change of pitch or origin, drag or movement into a clamped edge clears
the old remainder.

### Blood split editors

The window owns one document per file. A split retains document owners
and adds a binary tree of right or downward dividers. Each leaf owns a
tab order and selection. The active tab uses the document's live range
and scroll. Parked ranges are byte offsets rebased through the same
patch as undo and redo. Native input crosses the UTF-16 and fold
projection boundary once. Switching views ends coalesced typing, IME
and completion work. Only closing the last view retires a document.

Each visible passive editor retains its layout, syntax state and scroll.
The source painter discards its active control targets and installs a
group-local source and scrollbar target. A pointer press binds the group,
owner and revision before focus changes. A tab press either releases over
the same control or becomes a drag. Escape, resize, focus loss and member
changes cancel the drag. Animation moves drawn tabs independently of the
logical insertion thresholds. A drop rechecks both lists. Empty leaves
collapse, and a single leaf restores the ordinary title strip.

The optional window layout extension restores only reopened paths, rejects
cycles or duplicate owners within a group, and allocates fresh identities.
It cannot request additional files. Hidden panes keep their tab lists.
Only visible siblings can advance an outstanding syntax request, one per
tick after the focused editor. See `editor_groups.blood`, `group_storage.blood`
and the two-renderer restart and pointer checks in `tests/editor_groups.py`.

### Blood editor resize

A geometry change captures a visible caret in pane coordinates before
wrapping. The reflow restores its offset after comparison rows are aligned.
If the pane becomes too small, the visible position is clamped inside the
viewport and the preferred point survives until the pane grows again.
Edits, caret movement or manual scrolling supersede that point. The focused
side anchors both columns in a comparison. Horizontal pan clips the source
and sticky rows separately from the fixed gutter. The scroller has its own
margin in the standalone editor.

### Blood desktop input and preview zoom

The sender of a cycle key identifies both the document and its window
(document, detached preview, Settings or table). One press resolves the
next live destination, cancels captures and leaves focus on that window.
Closing a window removes it from the next traversal. Synchronous questions
own a weak native focus gate until dismissal. Presses in peer windows are
discarded. A monotonic cut-off drops any older queued input, including
paired IME payloads and magnification, before normal dispatch resumes.

Open, folder and save requests use the desktop service in live sessions.
Cancellation is a completed request with no path. Only service failure or
isolation selects the private browser. Both paths suspend pending drags.

The host packages one magnification factor and a logical focal point per
pinch event. The nearest visible page under the point supplies the anchor
until the next layout pass consumes it. Zoom is clamped and manual zoom
releases fit-to-image. Each preview owns its own scale and render requests.

### Inline edits and navigation in Blood

A setting draft owns the complete original value, a local edit history
and an input kind. Repainting a category preserves the draft. Return or
Tab validates numbers and single-line values against the current profile.
Multiline changes require an explicit Apply. Invalid data keeps the draft
in place. An external write to the same setting blocks stale submission.
Escape discards the draft, while resigning focus clears its IME composition
and pointer capture. An inactive search field cannot own a second caret.

Document name changes, line navigation, TeX documentation and symbol
renames borrow the existing menu ticket. The workspace retains the original
destination, document identity, selection and root. Remote file operations
also require the original project token and epoch. A reply carries only the
edited input. Dismissal withdraws the ticket. A repeated or obsolete reply
cannot create a file or apply a rename. Symbol changes still pass the
project scan and per-file review. Go to Page activates the preview's page
field. A reverse source jump returns key focus to the document.

### Blood AI providers

An absent provider setting follows the availability of the on-device Apple
model. A saved provider, including Off, takes precedence. Only a ready
model may own a new Apple request. Eligibility, setup, availability and
OS support live in the window and stay out of the saved profile. A one-shot
observation queues a fresh read on the main thread for each remaining
window. The next read re-arms observation. Activation and Check again
refresh the same state without a timer. Losing availability retires a
pending Git draft, restores any inline prompt and invalidates its proposal.
An availability change never switches to an HTTP provider. Settings and
worker replies distinguish `deviceNotEligible` from `modelNotReady`. Only
the latter signals that macOS is preparing the on-device model.

The Apple branch enters the cancellable assistant worker before credential
or network dispatch. It rechecks availability and creates one on-device
session per generation. The worker waits at most 135 seconds per call
within the overall 148-second process budget. Context overflow preserves
the inline prompt. A Git request with patches may retry once using the
same file names and statuses, with the same draft ticket and final index
check. Only reviewed text reaches the document or commit editor. See
`blood/ai_apple.blood`, `blood/native/AppleModel.swift` and
`blood/tests/apple_model.py`.

Settings own a connection phase and a separately retained list of model
IDs. Each request has a window, process token, provider, endpoint, model and
operation. A catalog refresh keeps the last good list usable. Switching
accounts drops the list. Model changes, cancel, closing Settings and provider
changes retire outstanding discovery. A Keychain update in flight finishes
against its original account. A second write cannot start before it settles.
A removal requires two actions against the same profile. The workspace admits
only an exact pending token before reading payloads. A late result for an old
account cannot populate a new one or reopen the window.

The one-shot worker gets structured input on stdin. For HTTP providers
it reads credentials via Blood UI for the chosen endpoint. The built-in
OpenAI profile accepts the system resolver’s addresses for its exact HTTPS
model list and Responses URLs. This accommodates synthetic DNS routing.
Custom HTTPS endpoints still require a public address on each socket.
TLS checks remain enabled. Authenticated requests never follow redirects.
Local servers can operate without a key. Credentials, prompts and responses
stay out of command arguments and tracing. The model list supplies IDs only.
Responses cannot change the transport address, request tools or follow a
redirect. Only a fixed category crosses the transport boundary for DNS,
connection, TLS or transfer failures. Failed HTTP bodies are discarded.
See `blood/ai_tests.blood`,
`blood/tests/ai_fixture.py` and `blood/tests/ai_settings.py`.

### Blood inline edits

The active window grants one inline editor a session ID, document owner,
revision, raw UTF-8 range, editor group, path and root. A new request
increments a local counter. A pending reply needs both counters, the live
target, the provider profile and the exact worker ticket. Changing source,
group or selection ends the session. Stop and prompt changes cancel the
worker. A new provider restores the original prompt and cancels review.

Workspace discovery is independent of generation. The existing file-index
worker lists names on demand. Only explicitly selected paths offered by
that session are admissible. The assistant worker checks disk attachments
against the workspace before transport. Open documents supply their
chosen buffers. Neither the absolute root nor the file index is part of the
provider request. On success the box parks the prompt and gives focus to
an editable proposal. Back reinstates the prompt. Apply consumes the
proposal once, checks the target again and records one new history entry.
The isolated HTTP journeys exercise both renderers, a lost owner, stopped
jobs, provider changes, linked files, recovery, IME and local undo.
