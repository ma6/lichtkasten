# Plan: Zeitleiste, Karte, Collage, Personen (prio c)

Tickets #31, #29, #30, #28. Stand: 22.12.2026, freigegeben.

## Context
Die Tickets aus prio a und prio b sind getestet und geschlossen. Du möchtest einen gemeinsamen Plan für die vier prio-c-Tickets.

Deine Entscheidungen:
- **Ort:** ein neuer Abschnitt ganz oben in der Seitenleiste mit „Zeitleiste“, „Karte“ und „Personen“, dazu je ein Eintrag im Menü Darstellung.
- **Gesichter:** zuerst aus. Beim ersten Öffnen von „Personen“ steht eine Erklärung mit Einschalt-Button; in den Einstellungen lässt es sich wieder abschalten.
- **Testen:** wie bei prio b am Ende gesammelt, mit einem Bundle und einer Testliste. Die Tickets schließe ich erst nach deinem Test.

Der Plan wird zusätzlich als `docs/plaene/zeitleiste-karte-personen.md` abgelegt und in den vier Tickets verlinkt. Die Vorentscheidungen aus [grundlagen.md](grundlagen.md) gelten weiter: OpenFreeMap mit MapLibre, `mwg-rs` im Sidecar, Vision nur auf dem Gerät.

**Umfang:** Alle drei Übersichten (Zeitleiste, Karte, Personen) zeigen nur die **gemerkten Ordner**, so wie die Tickets es sagen. Zuletzt geöffnete Ordner sind nicht dabei.

> **Ersetzt durch #47:** Die Übersichten zeigen die **Fotoordner** (eigene Liste, zuerst der Ordner Bilder, Einstellungen › Fotoordner). „Ordner merken“ ist nur noch ein Lesezeichen.

## Gemeinsame Bausteine

**A. Sammlungen statt nur Alben.**
- `openAlbum` ([folder.svelte.ts](../../src/lib/folder/folder.svelte.ts)) zeigt heute Fotos aus vielen Ordnern als virtuellen Ordner „/“. Das wird zu `openCollection({ kind, id, name })` verallgemeinert.
- Die Arten sind `album`, `timeline`, `place` (eine Gruppe von Fotos auf der Karte) und `person`.
- In Rust wird aus `album_entries` ([albums.rs](../../src-tauri/src/albums.rs)) ein allgemeiner Befehl `collection_entries(paths)`, der wie bisher `folder::entry_at` nutzt. Raster, Einzelansicht, Sterne, Tags, Ablage, Export und Diashow funktionieren dadurch ohne weitere Änderung.
- Neu im Kontextmenü: **„Im Ordner zeigen“**. Es öffnet den echten Ordner und wählt das Foto dort aus.

**B. Überschriften im Raster frei wählbar.** [PhotoGrid.svelte](../../src/lib/components/PhotoGrid.svelte) gruppiert heute nach Ordner (`dirOf`). Neu ist eine Eigenschaft `headingOf(entry) → string | null`. Die Ordneransicht behält `dirOf`; die Zeitleiste gruppiert nach Monat, etwa „Juli 2024“. Dabei bleibt `sectionLayout` unverändert.

**C. Index Schema 3.**
- Die Tabelle `photos` bekommt `lat` und `lon`. `backend.info()` liest GPS-Daten schon für die Infoleiste.
- Damit bekannte Fotos sie bekommen, setzt die Migration einmal ihre Änderungszeit zurück, sodass der Worker die Köpfe neu liest. Das ist ein Cache und kostet nur einmal Zeit.
- Neue Abfragen:
  - `photos_in(folders)`: Pfad, Aufnahmedatum, Ort
  - `faces…` (siehe #28)

**D. Seitenleiste und Menü.**
- Der neue Abschnitt „Übersicht“ steht über den Alben und enthält Zeitleiste, Karte und Personen.
- Im Menü Darstellung stehen dieselben drei Einträge, ohne neue Kürzel.
- Gibt es noch keine gemerkten Ordner, erscheint ein Hinweis: „Merk dir Ordner, damit ihre Fotos hier erscheinen.“

## #31 Zeitleiste
- **Inhalt:** alle Fotos und Videos der gemerkten Ordner aus dem Index, neueste zuerst, mit Überschriften je Monat (Baustein B).
- **Jahresleiste:** rechts am Rand eine schmale Leiste mit den Jahren. Ein Klick springt zum Jahr, ein Ziehen blättert, ähnlich wie in Apple Fotos.
- **Ohne Aufnahmedatum:** Solche Fotos zählen mit ihrem Änderungsdatum.
- **Ordner öffnen:** „Im Ordner zeigen“ öffnet den Ordner eines Fotos (Baustein A).
- **Leistung:** Die Liste kommt aus dem Index. Die Einträge (Sterne, Bearbeitung) liest `collection_entries` mit Fortschritt nach. Bei 20.000 Fotos soll die Zeitleiste in wenigen Sekunden stehen; das messe ich an deinem Nextcloud-Ordner.

## #29 Karte
- **Abhängigkeit:** `maplibre-gl` (BSD-3-Clause), danach `check-licenses.sh` und `make-notices.sh`.
- **Kartenstil:** Die Adresse steht als eine Konstante in `src/lib/map/style.ts`: `https://tiles.openfreemap.org/styles/liberty`.
- **Erstes Öffnen:**
  - Ein Satz sagt, was gesendet wird: „Die Karte lädt Kacheln von OpenFreeMap. Dabei sieht der Dienst deine IP-Adresse und den Kartenausschnitt, keine Fotos und keine Koordinaten.“
  - Darunter steht der Button „Karte laden“. Die Zustimmung wird gemerkt.
  - Vorher wird nichts geladen, auch nicht im Hintergrund.
- **Punkte:** Fotos mit Ort aus dem Index werden eine GeoJSON-Quelle mit eingebauter Bündelung (`cluster: true`). Kreise mit Anzahl zeigen die Bündel.
  - Ein Klick auf ein Bündel zoomt hinein.
  - Unten erscheint dazu ein Streifen mit den Vorschaubildern dieser Fotos. „Im Raster zeigen“ öffnet sie als Sammlung `place`.
  - Ein Klick auf ein Vorschaubild öffnet die Einzelansicht.
- **Kartenausschnitt:** Der erste Ausschnitt umfasst alle Fotos.
- **Namensnennung:** „© OpenStreetMap-Mitwirkende“ und „OpenFreeMap“ als Attribution-Control.
- **Offline oder Dienst gestört:** Der Hinweis lautet in Worten „Die Karte ist gerade nicht erreichbar. Deine Fotos mit Ort findest du trotzdem unten.“ Der Streifen mit allen Fotos mit Ort bleibt bedienbar.
- **CSP:** gezielt erweitert um `connect-src https://tiles.openfreemap.org`, `img-src` für dieselbe Adresse und `worker-src blob:` für MapLibre.
- **README:** unter „Privacy“ werden der Dienst und das Gesendete genannt.

## #30 Collage
- **Start:** über „Collage …“ in der Ablage (Aktion) und im Kontextmenü bei 2 bis 9 ausgewählten Fotos.
- **Dialog** mit großer Live-Vorschau, gebaut aus den Vorschaubildern mit CSS:
  - **Layout:** 6 Vorlagen, angeboten je nach Anzahl:
    - Raster automatisch
    - Nebeneinander
    - Untereinander
    - 1 groß + Rest rechts
    - 1 groß + Rest unten
    - Mosaik 2-3-2
  - **Format:** Quadrat, 4:3, 3:2, 16:9, Hochkant 4:5. Die Buttons sehen aus wie beim Zuschneiden.
  - **Abstand:** Regler von 0 bis 5 % der kurzen Kante.
  - **Hintergrund:** Weiß, Schwarz oder eigene Farbe (Farbwähler).
  - **Reihenfolge:** Fotos lassen sich in der Vorschau per Ziehen tauschen. Jedes Foto füllt seine Zelle mittig.
  - **Größe:** lange Kante 2048 oder 4096 px.
- **„Sichern …“** öffnet den Sichern-Dialog wie bei „Als Kopie speichern“, mit dem Vorschlag „Collage 2026-12-22.jpg“ im Ordner des ersten Fotos.
  - Eine vorhandene Datei wird nie ersetzt (`write_new`, Fehler `Exists`).
  - Als Format nehme ich JPEG mit 92 %.
- **Rust:** In `edit/collage.rs` holt `edit::macos::rendered` jedes Foto mit seiner Bearbeitung. Core Image skaliert es füllend auf seine Zelle, beschneidet es mittig und legt es auf eine Fläche in der Hintergrundfarbe. Geschrieben wird über den vorhandenen Weg `encode`, ohne Ortsangaben. Die Zellen rechnet `collage_cells(layout, n, aspect, gap)` als reine, getestete Funktion; Frontend und Rust nutzen dieselbe Logik, in Rust gespiegelt und mit Tests.
- **Originale bleiben unverändert.**

## #28 Personen
- **Einschalten:** Beim ersten Öffnen von „Personen“ steht dort: „Lichtkasten kann Gesichter in deinen gemerkten Ordnern finden und gleiche Personen zusammenfassen. Das passiert nur auf deinem Mac; nichts wird gesendet.“ Darunter der Button „Gesichter erkennen“. Die neue Einstellung `faces` steht in den Einstellungen unter „Allgemein“; ausschalten stoppt die Suche und löscht die Gesichtsdaten im Cache.
- **Erkennen (Rust, `src-tauri/src/faces/`):**
  - Ein Hintergrund-Worker wie beim Index geht die gemerkten Ordner durch.
  - Er nutzt `VNDetectFaceRectanglesRequest`, dann `VNGenerateImageFeaturePrintRequest` auf dem Ausschnitt jedes Gesichts (`regionOfInterest`) und dazu `VNDetectFaceCaptureQualityRequest`.
  - Winzige Gesichter unter etwa 4 % der Bildhöhe fallen weg.
  - Die Ergebnisse stehen in der Index-Tabelle `faces` (Pfad, Nummer, Bereich, Merkmalsvektor, Qualität) und sind ein Cache.
  - Fortschritt: „Gesichter werden gesucht: 1.200 von 18.000“.
- **Zusammenfassen:**
  - Gruppiert wird nach Ähnlichkeit der Merkmale (agglomerativ, Schwelle an echten Fotos kalibriert).
  - Gruppen ab 3 Gesichtern erscheinen als „Unbenannte Person“ mit dem besten Gesicht als rundem Bild.
  - **Ehrlicher Hinweis:** macOS bietet Apps keine echte Gesichtserkennung wie Apple Fotos an. Die allgemeinen Merkmale treffen gleiche Personen ordentlich, aber nicht perfekt. Deshalb lassen sich Gruppen von Hand korrigieren.
- **Ansicht „Personen“:**
  - Ein Raster runder Gesichter. Benannte stehen zuerst, mit der Zahl ihrer Fotos.
  - Ein Klick öffnet die Person als Sammlung `person`, also mit allen ihren Fotos im Raster.
  - In der Person stehen „Namen geben“ und „Nicht diese Person“ (entfernt das Gesicht des Fotos aus der Gruppe).
  - „Mit … zusammenlegen“ funktioniert per Ziehen einer Person auf eine andere.
- **Namen speichern:**
  - Wenn du eine Gruppe benennst, steht der Name im Sidecar jedes Fotos als `mwg-rs:Regions` (Typ Face, Bereich nach MWG mittig normalisiert). Lightroom, digiKam und Picasa-Nachfolger lesen das.
  - Gelesen wird `mwg-rs` auch aus fremden Sidecars; vorhandene Namen erscheinen also sofort.
  - Benannte Gesichter sind die Wahrheit, alles andere ist Cache.
- **Infoleiste und Suche:**
  - Die Infoleiste zeigt „Personen: Anna, Ben“.
  - Die Suche (`filter.ts`) findet Fotos auch über Personennamen.
  - `Entry` bekommt `people: string[]` aus dem Sidecar.
- **Schreibschutz:** In schreibgeschützten Ordnern lassen sich Namen nicht speichern; ein Hinweis sagt das.
- **README:** ein Abschnitt zu Personen mit Datenschutz, und unter „Privacy“ der Satz, dass die Gesichtsdaten im Cache liegen und Namen im Sidecar.

## Reihenfolge und Commits
1. Bausteine A, B und D mit #31 Zeitleiste
2. Baustein C mit #29 Karte
3. #30 Collage
4. #28 Personen, in mehreren Commits:
   - Erkennung und Cache
   - Gruppen und Ansicht
   - Namen im Sidecar
   - Suche und Infoleiste

Für die Commits gilt:
- Format `[#N] type(scope): …`.
- Die Doku ziehe ich im selben Commit mit.
- Gepusht wird nach jedem Ticket.
- `Closes` setze ich nicht; die Tickets schließe ich nach deinem Test.

## Prüfung
- **Je Schritt:** `cargo clippy --all-targets`, `cargo test`, `npm run check`, `npm test`.
- **Neue reine Funktionen mit Tests:**
  - Monatsgruppen und Jahresleiste
  - `collage_cells` in TS und Rust, mit gleichen Ergebnissen
  - Migration auf Schema 3 und GPS im Index
  - mwg-rs lesen und schreiben, Rundlauf mit Beispielen von Lightroom und digiKam
  - Gesichtsgruppen
  - Datenschutz: Die Karte lädt vor der Zustimmung nichts (Test auf den Zustand)
- **Kalibrierung:** Gesichter und Zeitleiste an deinem Nextcloud-Ordner, nur lesend. Ich messe dabei die Dauer: Zeitleiste in wenigen Sekunden, Gesichter im Hintergrund ohne spürbare Last.
- **Selbst:** im Dev-Build mit Screenshots, nur wenn du nicht am Rechner bist. Am Ende gibt es ein Bundle und eine Testliste je Ticket.

## Doku
- **README:** neue Abschnitte Zeitleiste, Karte, Collage, Personen; „Privacy“ (OpenFreeMap, Gesichtsdaten); das Sidecar-Format um `mwg-rs`.
- **docs/entwicklung.md:** Sammlungen, Index Schema 3, Karte und CSP, Collage, Modul `faces`.
- **docs/sprache.md:** die neuen Begriffe.
- **grundlagen.md:** Verweis auf den neuen Plan.

## Offene Punkte, die ich selbst entscheide und im Abschlussbericht nenne
Kürzel, genaue Schwellen, Layout-Details der Collage und die Formulierungen innerhalb von docs/sprache.md. Grundsätzliches lege ich dir vor, statt es durchzubauen, etwa wenn die Gesichtsgruppen zu schlecht sind oder die Zeitleiste zu langsam ist.

## Deploy
Keiner, bis du ein Release möchtest. Am Ende biete ich es einmal an.
