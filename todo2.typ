#show "[ ]": box(stroke: 1pt, height: 0.8em, width: 0.8em)
= To-dos
+ [x] improve editor responsiveness, especially when holding Backspace. Profile editing and other sluggish interactions on representative files, then measure the improvements.
+ [x] there's an issue with biber + Tectonic that prevents compilation. Test it with proper fixtures
+ [x] bring editor features (autoformat, lint, etc) to .bib files. Allow customisation e.g. automatic ordering
+ [x] we need our overleaf integration to make sense over a longer period than just a first interaction. Subsequent reconnections after the passage of time need to be accounted for. Firstly, we should be able to make edits without a connection - these edits should be stored and synced on reconnection. Local edits without online edits? Or vice versa? Those are easy and can be dealt with automatically. If it's a type of edit that git merges without question, that's OK too. Otherwise: we should get diff and deal with it properly with some sort of manual merge. The folder also requires a way to remember that it is an overleaf connected folder. (do this last - it should be a properly thought out feature)
+ [x] the diff in the right ribbon of the editor panel is distinct from the diff that we see in the git diff. We should use the same algo to determine both diffs?
+ [X] cursor jumps after autofixing. We should keep the cursor in the same place. Something like "pointing at the same thing in the syntax tree, or its nearest neighbour".
+ [X] file names in the title bar hover should not be formatted - monospace plaintext is better. Same with error codes in diagnostics
+ [x] scrolling in file explorer I cannot click on last file if the scrollbar pops up over it. Let me overscroll a little.
+ [X] highlighting some text in the editor panel should make search for matches of that highlight in the visible window and also highlight.
+ [X] add a routine to toggle between `\to_{}^{}` and `\xrightarrow[]{}`
+ [x] if there are local commits not yet pushed, the push button should be coloured/styled a lot more prominently
+ [x] \todo{} should be highlighted by default in tex docs
+ [x] converting to/from inline/display maths does not properly find the punctuation if there are whitespace / it somehow left whitespace after conversion. The whitespace must be completely removed.
+ [X] implement autofixes for LTeX issues (but allow toggling off)
+ [x] make it very easy to add names to a dict for LTeX or other linters or wtv to check to avoid triggering names as typos
+ [x] the autofit for adding `~` before a `\cite` doesn't work if the cite is on a new line. Fix
+ [x] if we convert a maths display to a starred variant, it should comment out any labels found. And similarly with going the other way.
+ [X] create a routine for removing (commenting out) unused labels, and for adding `\notag` or changing to starred equations (with labels removed) if labels are not referenced
+ [x] mismatched brackets should be highlighted like an error diag
+ [x] persistent redo/undo trees per file
+ [x] use existing PDF file as an auto-first preview while waiting for first compile
+ [x] sometimes while editing a tex file I will see 'note: "version 2" Tectonic command-line interface activated', not sure if this is an issue?
+ [X] my tex file doesn't compile, and I get a very vague 'Rc files read:' in the status line and that's IT. The error cleared after I cleared the biber cache. A part of the tex file is copied below -
```tex
\documentclass[11pt]{article}
\usepackage[margin=1in]{geometry}
\usepackage{amsmath,amssymb}
\usepackage{mathtools}
\mathtoolsset{showonlyrefs}
\usepackage{array,booktabs,longtable}
\newcounter{none} % for unnumbered tables

% \usepackage[color]{showkeys}
% \definecolor{refkey}{gray}{.75}
% \definecolor{labelkey}{gray}{.75}
\usepackage[
  colorlinks=true,
  linkcolor=blue,
  citecolor=blue,
  urlcolor=blue
]{hyperref}
\numberwithin{equation}{section}
\usepackage{amsthm}
\theoremstyle{plain}
\newtheorem{theorem}{Theorem}[section]
\newtheorem{corollary}[theorem]{Corollary}
\newtheorem{proposition}[theorem]{Proposition}
\newtheorem{lemma}[theorem]{Lemma}
\theoremstyle{definition}
\newtheorem{definition}[theorem]{Definition}
\theoremstyle{remark}
\newtheorem{remark}[theorem]{Remark}
\usepackage{todonotes}
\usepackage{refcheck}
\usepackage{biblatex}
\DeclareFieldFormat[article]{title}{\mkbibemph{#1}}
\renewbibmacro{in:}{}
\addbibresource{main-lh-shortened-notation-clean.bib}
\newcommand{\Ts}{\mathbf{T}}
\newcommand{\Ss}{\mathbf{S}}
\newcommand{\Ds}{\mathbf{D}}
\newcommand{\Ms}{M}
% Frozen and time-dependent generators.
\newcommand{\Tab}{\Ts_{-\infty,\beta}}
\newcommand{\Taz}{\Ts_{-\infty,0}}
\newcommand{\Tbt}{\Ts_\beta(\theta)}
\newcommand{\Tzt}{\Ts_{0}(\theta)}
% Transport and spectral projection.
\newcommand{\Kop}{\mathbf{K}}
\newcommand{\Pab}{\mathbf{P}_{-\infty}}
% Evolution families and Volterra iterates.
\newcommand{\Sb}{\Ss_\beta}
\newcommand{\Sz}{\Ss_{0}}
\newcommand{\Sin}{\Ss_{(n)}}
\newcommand{\Sinm}{\Ss_{(n-1)}}
\newcommand{\Siz}{\Ss_{(0)}}
\newcommand{\Sio}{\Ss_{(1)}}
\newcommand{\Sab}{\Ss_{-\infty}}
\newcommand{\Sabn}{\Ss_{-\infty,(n)}}
\newcommand{\Sop}{\Ss}
% Other operators.
\newcommand{\Aop}{\mathbf{A}}
\newcommand{\Bop}{\mathbf{B}}
\newcommand{\Fop}{\mathbf{F}}
\newcommand{\Dn}{\Ds_{n}}
\newcommand{\Dj}{\Ds_{j}}
\newcommand{\PP}{\mathbb{P}}
\newcommand{\Mt}{\Ms_{\tau}}
\newcommand{\Mtt}{\Ms_{\tau(\theta)}}
% End operator notation.

\title{
  Forced Leray--Hopf Nonuniqueness for 3D Navier--Stokes with Logarithmically
  Supercritical Diffusion at the Lions Exponent
}

\author{Calvin Khor and Xiaoyan Su}

\date{\today}

\begin{document}

\maketitle

\begin{abstract}
  We construct two distinct Leray--Hopf solutions, with the same force and zero
  initial datum, for the three-dimensional Navier--Stokes equations with
  generalised diffusion \(m( |\nabla| )\) given by the symbol
  \(m(r) = r^{2\alpha}\ell(r)\), where \(\alpha = \frac{5}{4}\) is the Lions
  exponent, \(\ell\) is positive and smoothly varying with index zero, and
  \(\ell \in L^2\left( (1,\infty);\frac{dr}{r} \right)\). The force belongs to
  the energy-dual space \(L_t^2\mathcal{V}'_m\) and is smooth for positive
  times. We also show that this condition is essentially optimal, with
  uniqueness when \(\ell\) is monotone and
  \(\ell \notin L^2\left( (1,\infty);\frac{dr}{r} \right)\). In particular, the
  construction shows nonuniqueness of solutions for every \(q > \frac{1}{2}\) to
  \[
    \partial_{t}u + u \cdot \nabla u + \nabla p + \frac{( - \Delta)^{\frac{5}{4}}}{\left( \log\left( e + ( - \Delta)^{\frac{1}{2}} \right) \right)^q}u
    = f,\quad\nabla \cdot u
    = 0.
  \]
  For \(\alpha < \frac{5}{4}\), and for the logarithmically supercritical
  diffusion with \(q > 1\), we also construct examples for
  \(f \in L_t^{1}L_x^2\). Our result is in contrast with the transition in the
  unforced case from global wellposedness at
  \(\ell \notin L^1\left( (1,\infty);\frac{dr}{r} \right)\), corresponding to
  \(q \leq 1\) (proven by Barbato, Morandin and Romito) to nonuniqueness of
  distributional solutions for \(q > 1\) (proven by Romito and Triggiano).
\end{abstract}

\section{Introduction}
\label{sec:introduction}

\printbibliography

\end{document}
```
+ [x] I would copy the whole file, but it made ttt very slow! Investigate why code blocks (possibly with named lang?) in typst are slow
+ [x] fmt for code blocks in tex too?
+ [X] why is it qr.typ is always opened when I open my Typst/ dir? I closed the workspace last with no files i think
+ [x] unmatched brackets/parens/etc must be highlighted very prominently like an error
+ [x] automatic label adding with editable defaults for sections (sec:section-title) subsections (ssec:), theorems, lemmas, defs, corollaries, figs, (thm:, lem:, def: cor:, fig:) and so on, eq: for equations,...
+ [x] automatic reference conversion: convert from "Theorem 3.12" to `Theorem \ref{thm:...}` and (4.1) to \eqref{eq:...}
+ [x] keyboard shortcut to open a 'quickfix panel' for which we can press a single key to do one of our bespoke autofix rules
+ [x] labels should have their assigned number in the labels subpanel
+ [x] the cursor position moves after autoformatting. For example i had
```tex
\[
\int_a^b f(x) dx
\]
```
which was autoformatted to
```tex
\[
    \int_a^b f(x) dx
\]
```
which is great BUT my cursor went all the way to after `\end{document}`. Fix

= Recent work
+ [x] Speed up iterative Tectonic builds and reuse Biber output when citation inputs have not changed. Reduce editor repaint work and reuse overlapping PDFium renders.
+ [x] Add Markdown compilation and live PDF preview with an editable Typst preamble in Settings.
+ [x] Expose TeX refactors, individual autofixes, and workspace actions in the command palette. Share context checks across the palette, Quick Fix, and the editor menu.
+ [x] Generate numeric TeX label keys using configurable prefixes and reserve existing project keys before allocating new ones.
+ [x] Fix stale Typst build results, preview tab handoff, and PDF export requests that could remain queued after failure.
+ [x] Reopen saved document windows after Cmd+Q, including tabs, active files, and preview sources.

= TeX and Explorer follow-ups
+ [x] Leave the Labels panel number blank for equations that `mathtools` leaves unnumbered with `showonlyrefs`.
+ [x] Anchor short TeX hovers close to their source and make single-symbol cards compact.
+ [x] Show the labelled source on hover over `\ref` and `\eqref`, including labels in included files.
+ [x] Move Comment out unused labels, Unnumber unused equations, and Add missing labels in this file into the File menu.
+ [x] Give each applicable TeX Quick Fix row a visible single-key shortcut.
+ [x] Offer arrow conversion, a math conversion submenu, and command inlining and extraction in TeX Quick Fix.
+ [x] Extract a selection such as `B^s_{p,1}` into an editable `\newcommand`, allow selected parts to become arguments, and review matching replacements throughout the file in a diff.
+ [x] Measure and improve repeated Undo and Redo when their shortcuts are held, keeping history and caret restoration correct.
+ [x] Show the branching undo history in Explorer and allow jumping to an earlier or alternate edit.
+ [x] Use consistent branch guides across Explorer trees and normal text color for primary row labels.
+ [x] very bad perf when there is a small extra window open, e.g. find window, workspace chooser, or the window that appears when we double click on the status bar. This window should not be on the hot path to maintain the main UI responsiveness
+ [x] similarly if the settings window is open.
+ [x] escape/de-escape labels with all sorts of funny chars for texlab diagnostics
+ [x] add right click in Undo History tree to open a diff between versions
+ [x] intelligent folder movement detection?
+ [x] for tex docs, clicking on pdf should seek by default. currently it is a cmd+click. this makes it match typst. In settings both typst and tex seek keyboard shortcut should hopefully be managed by a single setting?
+ [x] investigate how to turn off the 'alignment at & symbols' feature.
+ [x] investigate what autofix/autoformat features we have that make git diffs hard to read. I think there is a default setting that makes lines at most 80? chars? this needs to be adjustable/optional, there should be a better way for source hygeine.
+ [x] something is wrong with the recent workspaces list - my csandisk/GitHub/tiptoptyp folder has not been saved into the
+ [x] holding down redo/undo (so many different undos/redos in succession) is very laggy.
+ [x] mousing over the floating text should reset its timer and vertical displacement, but also reveal a 'x' on the left for dismissing
+ [x] the box for the full message that appears in the window from double clicking the status bar, it should be on the right of the list (unless theres no space)
+ [x] the cross in the .typ -> pdf seek which does not appear in the reverse seek (or in tex) is ugly and should be removed
+ [x] would like some other afterburner effects for the cursor. See neovide
+ [x] add effects that scale with the size of the change.
+ [x] optionally (but by default) log out the user action (what keyboard shortcut, or mouse action, etc) that caused the particular line in the status bar.
+ [x] add pdf previewer mode for extra extra low resource usage: if we choose to use the preview layout then since there is very little user interaction possible without the code editor, we should after 60 mins in this layout we should turn off / pause / hibernate as many things as possible, e.g. diagnostics lsps things that watch source etc. Turn them back on when we switch to a different layout, or do something that causes a different layout e.g. if we say seek to a spot in the source
+ [x] for internal links, or links to local files that can be previewed (text, code, images,...) if we mouse over the link, then we should (at the same timing as our normal hover) open a little preview window for the thing that the link is pointing at. there should also be a (very compact) title for this tiny window which contains source-level information about this link which we already collect in the references/labels subpanel: what is the label/tag? how many references? which we can click and jumps to the appropriate point in source (distinct from clicking on the internal link which jumps to that point in source)
+ [x] for external links, hover should have a popup that displays the target url. might be long so allow linewrap
+ [x] improve the `&` and `//` handling better. Instead of the current "Align columns at &." behavior, basically, i want the normal badness alignment only if the first column is less than X (default to 10) chars. Otherwise, it should indent at &s like multiline args in a python function. For example, one badness output is
```tex
\begin{align}
  \label{eq:temperature-energy}
  \partial_t\nrm{\tilde\theta}_{H^{-1}}^2 & \leq
        \frac12\norm{\tilde u}_{L^2}^2 \notag                                \\
                                          & \quad + C(1 + \norm{A_1}_{L^\infty})
        \nrm{\tilde\theta}_{H^{-1}}^2 \notag \\
                                          & \quad + Cr\nrm{\tilde\theta}_{H^{-1}}^{2-2/r}, \qquad r \geq 4.
\end{align}
```
I instead want it to be
```tex
\begin{align}
  \label{eq:temperature-energy}
  \partial_t\nrm{\tilde\theta}_{H^{-1}}^2
    & \leq  \frac12\norm{\tilde u}_{L^2}^2 \notag \\
    & \quad + C(1 + \norm{A_1}_{L^\infty}) \nrm{\tilde\theta}_{H^{-1}}^2 \notag \\
    & \quad + Cr\nrm{\tilde\theta}_{H^{-1}}^{2-2/r}, \qquad r \geq 4.
\end{align}
```
Also separately have the option to not align the `\\`s, I actually have no idea whats causing the example above to have such large whitespace before the `\\`?

+ [x] add previews for the effects in the settings window
+ [x] separate out tex and typst tools into two separate windows (if there are common settings add a small subtext saying (common with tex) or viceversa)
+ [x] fix the issue with command extraction/inlining. From chat:
```
Why they might be missing
I've found a significant limitation in our implementation. The safety analysis examines the entire file. An unrelated, unrecognised command or environment can suppress these actions altogether.

In particular, extraction understands your \mathtoolsset, \newtheorem and \DeclareFieldFormat declarations, whereas inlining lacks that same support. Definitions imported from other files are also unsupported.

That makes availability unnecessarily restrictive for real mathematical papers, even when the specific expression is straightforward to refactor.
```
- [x] add a max opacity value (default = 80%) to the floating status logs as they are covering the work area. Also the 'x's should dismiss all the floats at once.
- [x] add configurability to the floating status lines
- [x] add bracket conversion (\left\right, \big\big, plain brackets, etc)
- [x] add rangle/langle to the our bracket detecting stuff for detecting orphaned delimiters. Also impl the bra-ket style brackets, we are currently highlighting them wrongly.

- [x] Review https://pdf-arena.com/panorama/ against PDFium. Keep PDFium for now; see docs/pdf-renderer-review.md.
- [ ] many windows scroll without using the native mac scroll. why? for example when choosing a workspace. Or clicking the ttt on top left and choosing a window specific theme. Or the file explorer subpanel. Git subpanel. etc. fix
- [x] Give Typst and TeX distinct t and TeX file marks in tabs and file lists.
- [x] similar to the above - why arent we using the default mac os file opening window, when choosing a workspace etc? is it not exposed by blood ui? it should be. if not, please open a github issue, and work around it for now.
- [x] there are some unnecessary popups still around. For example when i choose the Editor Font Weight it opens a popup when it could just turn the number i clicked into an editable display. Audit all such popups and remove as many as possible. If we must have them, then make sure the popup keeps focus, as when other windows take the focus they cannot take any keypresses
- [x] cmd+\` for switching windows of ttt is not supported.
- [ ] Support splitting the editor pane into multiple views, which each manage their own set of tabs.
- [ ] soft blur does not blur the background at all. Im not sure what it does, but at high effect level text underneath is still very legible which is not at all right.
- [ ] I noticed that the comfy background colour does not match the transparent window colour at all. And this is only visible on my screen, not in the normal mac os screenshot. Mac OS is adding some HDR adjustment to the colours. I added a HDR screenshot. can you colour-match the comfy background? the amount differs based on the type of window effect (soft blur / window) + the amount of window opacity.
- [x] Use native macOS scrollbars for the editor, sidebar and Problems. Other dialogs retain their existing scroll controls.
- [x] Show a draggable scrollbar in the file explorer when its rows overflow.
- [ ] impl generic AI/LMM integration for use in later features (see below and also consider other uses)
- [ ] Auto suggest a commit desc if we have an AI provider hooked up
- [ ] implement AI suggestion box, at cursor I can cmd+I and then an inline textbox should appear asking for us to prompt a connected agent (e.g. API credits from openAI?). Also add opencode and lmstudio (or the agentic version?) integration. Figure out a good way to give various contexts to the AI e.g. workspace files, or selection for context, or the whole file + hole at the invocation point
- [x] Do not underline matched brackets when highlighting the cursor pair.
- [ ] Review other highlights for unnecessary underlines.
- [x] errors in blood UI should be the blood red, not a dark red
- [x] Show inline error messages, including on long lines and for external compiler errors.
- [x] Keep stale LSP errors visible through edits until their provider publishes a replacement.
- [x] Link the Rust and Blood feature inventory and parity assessment from the project documentation.
- [ ] mousing over the equation number generated by a \label in the preview should reveal the label reference from the latex code, and number of refs
- [x] Syntax-highlight code in hover cards, including inline code and TeX or Typst fences.
- [x] I'm unable to pinch to zoom in the preview?
- [x] Preserve the visible caret position when resizing the editor panel.
