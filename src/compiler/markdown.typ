#import "@preview/cmarker:0.1.10"
#import "@preview/mitex:0.2.7": mitex

#let accent = rgb("#245767")
#let border = rgb("#cbd6d9")

#set page(paper: "a4", margin: (x: 23mm, y: 20mm), numbering: "1")
#set text(font: "Libertinus Serif", size: 11pt, fill: rgb("#243236"))
#set par(leading: 0.7em, spacing: 0.95em)
#set table(inset: 6pt, stroke: 0.5pt + border)

#show heading.where(level: 1): set text(size: 24pt, fill: accent)
#show heading.where(level: 2): set text(size: 17pt, fill: accent)
#show link: set text(fill: accent)
#show link: underline
#show raw.where(block: true): block.with(
  width: 100%, fill: rgb("#f1f5f6"), inset: 10pt, radius: 3pt,
)

#let render-markdown(body) = cmarker.render(
  body,
  math: mitex,
  raw-typst: false,
  scope: (image: (source, ..args) => image(source, ..args)),
  task-list-marker: checked => box(
    width: 0.85em, height: 0.85em, baseline: 0.08em, radius: 1pt,
    stroke: 0.6pt + accent,
    fill: if checked { accent },
  ),
)
