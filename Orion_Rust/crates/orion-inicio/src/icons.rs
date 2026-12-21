//! Ícones de traço fino (16px), embutidos como SVG.
macro_rules! ic { ($n:ident, $p:expr) => { pub const $n: &str = concat!("<svg class=\"i\" viewBox=\"0 0 16 16\">", $p, "</svg>"); }; }
ic!(I_PLUS, "<path d=\"M8 3v10M3 8h10\"/>");
ic!(I_MINUS, "<path d=\"M3 8h10\"/>");
ic!(I_X, "<path d=\"M4 4l8 8M12 4l-8 8\"/>");
ic!(I_UP, "<path d=\"M8 13V3M4 7l4-4 4 4\"/>");
ic!(I_MIC, "<rect x=\"6\" y=\"2\" width=\"4\" height=\"8\" rx=\"2\"/><path d=\"M3.5 8a4.5 4.5 0 009 0M8 12.5V14\"/>");
ic!(I_WAVE, "<path d=\"M3 6v4M6 4v8M9 2.5v11M12 5v6M14.5 7v2\"/>");
ic!(I_FOLDER, "<path d=\"M2 5a1 1 0 011-1h3l1.5 1.5H13a1 1 0 011 1V12a1 1 0 01-1 1H3a1 1 0 01-1-1z\"/>");
ic!(I_STOP, "<rect x=\"4.5\" y=\"4.5\" width=\"7\" height=\"7\" rx=\"1\"/>");
ic!(I_CHEV, "<path d=\"M4 6l4 4 4-4\"/>");
ic!(I_SEARCH, "<circle cx=\"7\" cy=\"7\" r=\"4.5\"/><path d=\"M10.5 10.5L14 14\"/>");
ic!(I_EYE, "<path d=\"M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z\"/><circle cx=\"8\" cy=\"8\" r=\"2\"/>");
ic!(I_FIT, "<path d=\"M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10\"/>");
ic!(I_GEAR, "<circle cx=\"8\" cy=\"8\" r=\"2.2\"/><path d=\"M8 1.8v1.6M8 12.6v1.6M1.8 8h1.6M12.6 8h1.6M3.6 3.6l1.1 1.1M11.3 11.3l1.1 1.1M12.4 3.6l-1.1 1.1M4.7 11.3l-1.1 1.1\"/>");
ic!(I_PLAY, "<path d=\"M5 3.5v9l7-4.5z\"/>");
ic!(I_PAUSE, "<path d=\"M5.5 3.5v9M10.5 3.5v9\"/>");
