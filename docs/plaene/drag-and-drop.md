# #71–#76 Drag and drop

## Ziel

Fotos ziehen soll so selbstverständlich sein wie im Finder: Die Ablage ist
da, wenn man sie braucht, Fotos lassen sich in den Finder, in Mails und in
Upload-Felder im Browser ziehen, und das Ziel sagt vorher, was passiert.

## Tickets

1. **#71** Ablage erscheint beim Ziehen (mit gemeinsamem Zieh-Zustand
   `src/lib/drag.svelte.ts`)
2. **#72** Fotos aus dem Fenster ziehen: Finder kopiert, Browser lädt hoch
3. **#73** Aus Ablage und Einzelansicht ziehen
4. **#74** Zeiger sagt, was passiert; ⌥ kopiert statt zu verschieben
5. **#75** Von außen auf Ablage oder Album ziehen
6. **#76** Ordner klappen beim Ziehen auf, Seitenleiste scrollt mit

## Entscheidungen

- **Im Fenster Pointer-Events, draußen natives Ziehen.** HTML-Drag-and-drop
  nimmt Tauri für Dateien von außen. Innerhalb des Fensters bleibt das
  eigene Ziehen mit Etikett am Zeiger; verlässt der Zeiger das Fenster,
  übergibt Lichtkasten an ein macOS-Ziehen mit den Dateien
  (`src-tauri/src/drag.rs`, ohne neue Abhängigkeit über `objc2-app-kit`).
- **Nach draußen nur Kopieren.** Die Zieh-Quelle erlaubt nur die Operation
  „Kopieren“. Der Finder verschiebt so nie ein Original, auch nicht auf
  derselben Platte, und das Ziehen auf den Papierkorb tut nichts.
- **Bearbeitete Fotos gehen als bearbeitete Fassung raus**, wie in Apple
  Fotos: Was man sieht, kommt an. Die JPEG-Fassung wird beim Start des
  Ziehens im Cache gerechnet (`…/Caches/…/drag/`, beim nächsten Ziehen und
  App-Start geleert), nie neben dem Original. Name wie das Original, Endung
  `.jpg`. Videos und unbearbeitete Fotos gehen als Originaldatei.
- **Zurück ins Fenster** gezogen, gelten wieder die Ziele in Lichtkasten
  (Ordner, Album, Ablage). Woanders losgelassen passiert nichts; ein eigenes
  Ziehen öffnet nie einen Ordner.
- **Ablage taucht beim Ziehen auf**, auch leer oder zugeklappt, und kehrt
  danach in den alten Zustand zurück, wenn nichts in ihr abgelegt wurde.
- **⌥ kopiert auf einen Seitenleisten-Ordner** statt zu verschieben, wie im
  Finder. Begleitdaten (Sterne, Tags) kommen mit, nie wird überschrieben,
  ⌘Z legt die Kopien in den Papierkorb. Das ist ein weiterer erlaubter Weg
  zu neuen Bilddateien (Grundprinzip 5 in [CLAUDE.md](../../CLAUDE.md)).
- **Von außen auf Ablage oder Album** fügt hinzu, statt den Ordner zu
  öffnen; überall sonst bleibt es beim Öffnen.
- **Windows und Linux**: Ziehen bleibt dort vorerst im Fenster (#33).
