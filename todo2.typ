#show "[ ]": box(stroke: 1pt, height: 0.8em, width: 0.8em)
= To-dos
+ [x] improve editor responsiveness, especially when holding Backspace. Profile editing and other sluggish interactions on representative files, then measure the improvements.
+ [x]  theres an issue with biber + Tectonic that prevents compilation. test it with proper fixtures
+ [x] bring editor features (autoformat, lint, etc) to .bib files. allow customisation e.g. automatic ordering
+ [x] we need our overleaf integration to make sense over a longer period than just a first interaction. Subsequent reconnections after the passage of time need to be accounted for. Firstly, we should be able to make edits without a connection - these edits should be stored and synced on reconnection. Local edits without online edits? Or vice versa? Those are easy and can be dealt with automatically. If it's a type of edit that git merges without question, that's OK too. Otherwise: we should get diff and deal with it properly with some sort of manual merge. The folder also requires a way to remember that it is an overleaf connected folder. (do this last - it should be a properly thought out feature)
+ [x] the diff in the right ribbon of the editor panel is distinct from the diff that we see in the git diff. We should use the same algo to determine both diffs?
+ [x] cursor jumps after autofixing. we should keep the cursor in the same place. something like "pointing at the same thing in the syntax tree, or its nearest neighbour".
+ [x] file names in the titlebar hover should not be formatted - monospace plaintext is better. Same with error codes in diagnostics
+ [x] scrolling in file explorer i cannot click on last file if the scrollbar pops up over it. let me overscroll a little.
+ [x] highlighting some text in the editor panel should make search for matches of that highlight in the visible window and also highlight.
+ [x] add a routine to toggle between `\to_{}^{}` and `\xrightarrow[]{}`
+ [x] if there are local commits not yet pushed, the push button should be colored/styled a lot more prominently
+ [x] \todo{} should be highlighted by default in tex docs
+ [x] converting to/from inline/display math does not properly find the punctuation if there are whitespace / it somehow left whitespace after conversion. the whitespace must be completely removed.
+ [x] implement autofixes for LTeX issues (but allow toggling off)
+ [x] make it very easy to add names to a dict for LTeX or other linters or wtv to check to avoid triggering names as typos
+ [x] the autofix for adding `~` before a `\cite` doesn't work if the cite is on a new line. fix
+ [x] if we convert a math display to a starred variant, it should comment out any labels found. And similarly with going the other way.
+ [x] create a routine for removing(commenting out) unused labels, and for adding `\notag` or changing to starred equations (with labels removed) if labels are not referenced
+ [x] mismatched brackets should be highlighted like an error diag
+ [x] persistent redo/undo trees per file
+ [x] use existing pdf file as a auto-first preview while waiting for first compile
+ [x] sometimes while editing a tex file i will see 'note: "version 2" Tectonic command-line interface activated', not sure if this is an issue?
+ [x] my tex file doesn't compile and i get a very vague 'Rc files read:' in the status line and thats IT. The error cleared after i cleared the biber cache. a part of the tex file is copied below -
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
+ [x] i would copy the whole file but it made ttt very slow! investigate why codeblocks (possibly with named lang?) in typst are slow
+ [x] fmt for code blocks in tex too?
+ [x] why is it qr.typ is always opened when i open my mytypst/ dir? I closed the workspace last with no files i think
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
