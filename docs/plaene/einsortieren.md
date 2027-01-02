# #59 Ordner einsortieren, #60 Ordner überwachen, #119 im Hintergrund

## Ziel

Neue Fotos und Videos (Speicherkarte, Downloads, AirDrop) landen ohne
Handarbeit nach Datum geordnet und einheitlich benannt in den eigenen
Fotoordnern. Von Hand für einen Ordner (Datei › Einsortieren › Ordner einsortieren …) und
automatisch für überwachte Ordner.

Das ist eine bewusste Ausnahme zu den Grundprinzipien 1 und 5 in
[CLAUDE.md](../../CLAUDE.md): Lichtkasten *kopiert* in einen selbst gewählten
Zielordner. Es gibt weiter keine Bibliothek und keinen App-Ordner. In der App
heißt es „Einsortieren“, nicht „Importieren“, damit klar ist, dass nichts in
eine Bibliothek wandert.

## Tickets

1. **#59** Ordner einsortieren: Regeln, Ablage, Befehl von Hand, Einstellungen
2. **#60** Ordner überwachen und automatisch einsortieren (baut auf #59 auf)
3. **#69** „Ordner einsortieren nach …“: Ziel für einen Lauf frei wählen
4. **#119** Im Hintergrund einsortieren, auch bei geschlossenem Fenster

## Entscheidungen

- **Ablage aus Vorgaben, keine freien Muster.** Ordner: `yyyy/mm` (Standard),
  `yyyy/yyyy-mm-dd`, `yyyy` oder alles in einen Ordner. Name:
  `IMG_yyyymmdd-HHMMSS` (Videos `VID_…`, Standard) oder Originalname. Freie
  Platzhalter wären Fachkram für die Zielgruppe.
- **Endung aufgeräumt (#61).** Beim Namen nach Datum wird `.jpeg`/`.jpe` zu
  `.jpg` und `.tiff` zu `.tif`, Begleitdateien ziehen mit. Beim Originalnamen
  bleibt die Endung (nur klein). Hätten zwei Dateien einer Gruppe danach
  dieselbe Endung, bleibt sie für die Gruppe unverändert.
  Beim Duplikat-Vergleich zählt auch die alte Schreibweise im selben Ordner
  (`IMG_1.jpeg` für `IMG_1.jpg`, #63): gleicher Inhalt wird nicht kopiert,
  anderer Inhalt belegt den Namen.
- **Ein Ziel für alle Quellen.** Ein Zielordner für Fotos, optional ein
  eigener für Videos; ohne ihn landen Videos bei den Fotos.
- **Ziel für einen Lauf (#69).** „Ordner einsortieren nach …“ fragt nach
  Quelle und Ziel. Fotos und Videos gehen beide in dieses Ziel; Ablage,
  Name und Originale kommen aus den Einstellungen. Das Ziel wird nicht
  gespeichert, die Einstellungen bleiben unverändert.
- **Datum:** Fotos aus EXIF `DateTimeOriginal` (ImageIO), Videos aus dem
  `mvhd`-Atom (UTC, in Ortszeit umgerechnet), sonst das Änderungsdatum.
- **Namensgleichheit:** fortlaufend `-1`, `-2`, …; nie überschreiben. Kopiert
  wird in eine versteckte Hilfsdatei im Zielordner; den endgültigen Namen
  bekommt sie per `renamex_np(RENAME_EXCL)`, das fehlschlägt statt zu
  überschreiben, wenn der Name inzwischen belegt ist. Eine abgebrochene Kopie
  hinterlässt nie eine halbe Datei unter einem echten Namen.
- **Gleicher Inhalt schon im Ziel** (gleicher Grundname, gleiche Größe,
  Byte für Byte gleich): nicht kopieren, gilt als einsortiert.
- **Gleicher Inhalt unter anderem Namen (#78):** Ohne EXIF zählt das
  Änderungsdatum, zwei gleiche Downloads bekämen so verschiedene Namen.
  Deshalb vergleicht Lichtkasten zusätzlich mit allen Dateien gleicher
  Größe im Zielordner und mit dem, was der Lauf schon kopiert hat. Nur für
  Fotos ohne Begleitdatei, damit keine Begleitdatei liegen bleibt.
- **Foto und RAW mit gleichem Stamm** (`IMG_1.jpg`, `IMG_1.dng`) bekommen
  denselben neuen Stamm, damit sie zusammenbleiben.
- **Begleitdateien** (`.xmp`) gehen mit und bekommen den neuen Namen.
- **Originale:** bleiben im Quellordner (Standard). In den Papierkorb nur,
  wenn das in den Einstellungen gewählt ist, nach geprüfter Kopie, nie
  endgültig. Ohne Papierkorb (Netzlaufwerk) bleiben sie liegen.
- **Schon einsortiert** merkt sich der Cache (Pfad, Größe, Änderungsdatum),
  damit liegengebliebene Originale nicht bei jedem Durchlauf neu geprüft
  werden. Ist der Cache weg, fängt die Duplikat-Prüfung das ab.
- **Gedächtnis im Zielordner (#88):** `.lichtkasten-einsortiert` im
  Wurzelordner jedes Ziels hält die SHA-256 jedes einsortierten Fotos und
  Videos (eine Zeile je Datei, angehängt; Konfliktkopien der Synchronisation
  werden mitgelesen). Steht ein Original dort und fehlt seine Kopie im Ziel,
  wurde sie von Hand gelöscht: nicht kopieren, Original bleiben lassen (nie
  Papierkorb, es könnte die letzte Kopie sein). Ausweg: „Trotzdem
  einsortieren“ in Zusammenfassung und Hinweis, „Vergessen …“ in den
  Einstellungen (Datei in den Papierkorb). Nicht nachträglich erfasst:
  Was noch im Ziel liegt, kommt über den Duplikat-Vergleich hinzu.
- **Keine Schleife:** Ein Ziel innerhalb einer Quelle (oder umgekehrt) wird
  abgelehnt.
- **Überwachung (#60)** läuft, solange Lichtkasten läuft, mit #119 auch ohne Fenster. Eine Datei wird
  erst übernommen, wenn Größe und Änderungsdatum einige Sekunden gleich
  bleiben. Beim Start und beim Einschalten wird einmal alles abgearbeitet.
- **Im Hintergrund (#119, nur macOS):** eigener Switch, Standard aus. Er
  wirkt nur mit eingeschalteter Überwachung und mindestens einem Ordner.
  - Dieselbe App läuft weiter, kein zweites Programm. Das Fenster wird
    geschlossen, nicht versteckt: Der größte Teil des Speichers gehört der
    Webansicht und wird so frei. Ohne Fenster kein Dock-Symbol, dafür ein
    Symbol in der Menüleiste (das auch mit Fenster da ist).
  - Start mit dem Mac als Anmeldeobjekt (`SMAppService.mainApp`), sichtbar
    in den Systemeinstellungen. Eingetragen wird es nur beim Einschalten;
    wer es dort abschaltet oder entfernt, bekommt es nicht von selbst zurück,
    sondern einen Hinweis mit Knopf beim Switch.
  - Jeder Start von Hand zeigt das Hauptfenster. Still ist nur der Start
    durch macOS beim Anmelden; im Zweifel öffnet sich das Fenster.
  - Ein geladenes Update wird kurz nach dem Schließen des letzten Fensters
    installiert, mit einem Neustart ohne Fenster (#126).
  - ⌘Q fragt, ob Lichtkasten weiterlaufen soll (#125), sonst schaltet man
    das Einsortieren aus Gewohnheit ab. „Immer“ merkt sich das (Switch in
    den Einstellungen nimmt es zurück). Zweimal ⌘Q beendet ganz, ebenso das
    Symbol in der Menüleiste. Nicht gefragt wird über das Dock, beim
    Abmelden und beim Neustart nach einem Update, damit die Frage nie das
    Ausschalten aufhält.
  - Ausschalten ohne Fenster beendet die App nach dem laufenden Durchgang.
  - Mitteilungen nur ohne Hauptfenster, sonst genügt der Hinweis darin. Ein
    Klick öffnet den Zielordner, bei Problemen die Einstellungen. Ohne
    Erlaubnis bleibt das Menü am Symbol.
  - Ein Problem (Ziel fehlt) zählt nur, wenn etwas zum Einsortieren da ist,
    und wird einmal gemeldet, bis es behoben ist.
  - Gesichts- und Inhaltserkennung und das Lesen der Fotoordner ruhen, bis
    wieder ein Fenster offen ist.

## Offene Fragen

Keine.
