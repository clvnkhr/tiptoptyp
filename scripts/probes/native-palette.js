window.tttProbePalette = (paper = [255, 255, 255], ink = [0, 0, 0], accent = [79, 140, 255]) => {
  const border = '1px solid transparent';
  window.tiptoptypSetPalette(paper, ink, border, border, accent);
};
window.tttProbeDarkZoom = () => window.tttProbePalette([40, 40, 40], [235, 219, 178], [250, 189, 47]);
