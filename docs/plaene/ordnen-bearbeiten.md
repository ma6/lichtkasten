# prio-b: ordnen, bearbeiten, ausgeben

## Context

Die prio-a-Tickets sind fertig und getestet. Du möchtest einen gemeinsamen
Plan für alle 15 prio-b-Tickets: #13–#27.

**Deine Vorgaben:**
- **Reihenfolge:** Ordnen zuerst, also erst das, was man täglich braucht.
- **Durchbauen:** Ich baue alles am Stück durch, und du testest am Ende gesammelt.

**Folgen daraus:**
- Jedes Ticket wird wie gewohnt einzeln committet und gepusht.
- Am Schluss kommt **ein** Bundle mit einer Testliste.
- Geschlossen werden die Tickets erst nach deinem Test.
- Weil du zwischendurch nicht testest, prüfe ich jede Etappe selbst im Dev-Build: per Screenshot und mit CGEvent-Klicks, aber nur, wenn du gerade nicht am Rechner arbeitest.

**Ablage des Plans:** Er wird nach der Freigabe zusätzlich als `docs/plaene/ordnen-bearbeiten.md` abgelegt und in allen 15 Tickets verlinkt. Er baut auf den Entscheidungen in [grundlagen.md](grundlagen.md) auf: Sidecar-Format, Index im Cache, Core Image, schreibgeschützte Ordner.

---

## Gemeinsame Bausteine

Diese Bausteine entstehen einmal und werden mehrfach genutzt:

| Baustein | Wo | Für |
|---|---|---|
| **A. Index** (SQLite im Cache) | `src-tauri/src/index.rs` | #13, #14, #17, #19 |
| **B. XMP für mehr Felder** | `xmp.rs`, `sidecar.rs` | #16, #19, #20–#23 |
| **C. Dateibefehle mit Rückgängig** | `files.rs`, Frontend-Verlauf | #27, #18 |
| **D. Render-Weg mit Core Image** | `src-tauri/src/edit/` | #20–#26 |
| **E. Fortschritt mit Abbrechen** | Tauri-`Channel` + `cancel_*` | #14, #25, #27 |

### A. Index
- **Technik:** `rusqlite` mit `bundled`; MIT, SQLite ist gemeinfrei, Lizenzprüfung gehört dazu. Die Datenbank liegt unter `~/Library/Caches/<id>/index.sqlite`.
- **Tabelle `photos`:** path (PK), folder, name, size, mtime, taken, width, height, rating, tags (JSON), albums (JSON), sidecar_mtime.
- **Befüllen:**
  - Ein Hintergrund-Worker liest nur Dateiköpfe, also Aufnahmedatum und Maße, wie es `info()` ([thumbs/macos.rs](../../src-tauri/src/thumbs/macos.rs)) schon tut.
  - Die Reihenfolge ist: zuerst der offene Ordner, dann die gemerkten.
  - Neu gelesen wird nur, was sich geändert hat (mtime und Größe).
- **Quelle der Wahrheit** bleiben Dateien und Sidecars. Fehlt die Datenbank oder ist sie kaputt, wird sie gelöscht und neu aufgebaut. Ein Test belegt das.
- **Was im Frontend landet:** `Entry` ([folder.rs](../../src-tauri/src/folder.rs)) bekommt `taken`, `tags` und `albums`.
  - `scan_folder` liefert sofort, was der Index schon weiß.
  - Später folgt ein Ereignis `index://updated` mit den Nachträgen für den offenen Ordner, das mit `mergeEntries` eingepflegt wird.
- **Sortieren und Filtern im Frontend:** Bei 50.000 Einträgen sind das unter 10 ms. Der Index erspart vor allem das Öffnen der Dateien und trägt die Alben über Ordner hinweg.
- **Überwachen (#11) hält ihn aktuell:** `fs://changed` stößt die Nachlese an.

### B. XMP für mehr Felder
- `xmp.rs` wird von „nur Sterne“ auf eine kleine Feldliste verallgemeinert: `read(xml) -> Fields` und `with(xml, change) -> bytes`.
- **Felder:**
  - `xmp:Rating` gibt es schon.
  - `dc:subject` als `rdf:Bag` von `rdf:li`, also die Tags.
  - `lichtkasten:albums` als Bag aus ID und Name.
  - `lichtkasten:edit`, das Rezept, als JSON in einem Element mit CDATA. So bleibt das Format für andere Programme unsichtbar und lässt sich leicht erweitern.
- **Bleibt wie bisher:**
  - Geändert werden nur die betroffenen Bytes.
  - Rundlauf-Tests mit den vorhandenen Beispielen von Lightroom, darktable und digiKam.
  - Atomar schreiben, nur bei Änderung, fremde `stem.xmp` nur lesen.
- `sidecar.rs` bekommt allgemeine Befehle (`update_sidecars(folder, names, change)`) mit den Fehlerfällen von #12. `rate_photos` geht darin auf.

### C. Dateibefehle mit Rückgängig
- **`files.rs`:**
  - `rename_photo` und `move_photos`, jeweils mit eigener Begleitdatei.
  - Fremde `stem.xmp` ziehen nur mit, wenn kein anderes Foto den Stamm teilt; dafür gibt es schon `own_sidecars` aus `trash.rs`.
  - Ein Name wird nie überschrieben: Ist er belegt, kommt ein Fehler mit Vorschlag.
- **Rückgängig:** Die gemeinsame Liste in [folder.svelte.ts](../../src/lib/folder/folder.svelte.ts) bekommt die Schritte `rename` und `move`. Ein Schritt merkt sich alte und neue Pfade; zurück geht es per `rename`, mit Prüfung vorher.

### D. Render-Weg mit Core Image
- **Ein Weg für alles, damit alles gleich aussieht:** `render(path, recipe, max_size) -> CGImage` in `edit/macos.rs` hinter dem `ImageBackend`. Neue Abhängigkeit: `objc2-core-image`.
- **Rezept** (`edit/recipe.rs`, rein und getestet):
  - geordnete Schritte, nämlich Drehen, Zuschneiden, Gerade richten, Auto, Licht, Farbe, Schwarzweiß/Sepia, Schärfen und Rote Augen
  - jeweils mit Werten und einer Version
- **Cache:** Vorschaubilder und `lk-image` hängen einen Hash des Rezepts an den Cache-Schlüssel. Ein bearbeitetes Foto sieht deshalb im Raster, in der Einzelansicht, in der Diashow und im Export gleich aus.
- **Vorschau beim Ziehen eines Reglers:** Rust rendert in Bildschirmgröße aus einem zwischengespeicherten Ausgangsbild (`CIImage` im Speicher, ein Foto). Das läuft höchstens alle 50 ms über `lk-image` mit Rezept-Hash. Das Ziel ist eine flüssige Vorschau bei 12 MP.

### E. Fortschritt mit Abbrechen
Das Muster aus `scan_folder` (Channel) und `cancel_*` gilt für längere Läufe:
- Unterordner einlesen
- Export
- Verschieben vieler Dateien

Der Fortschritt erscheint als Hinweis unten, mit „Abbrechen“.

---

## Etappe 1: Finden (#13, #17, #14)

**#13 Sortieren**
- **Kriterien:** Name, Aufnahmedatum, Größe, jeweils auf- und absteigend.
- **Bedienung:** im Menü „Darstellung › Sortieren nach“ und als kleines Aufklappmenü in der Kopfzeile des Rasters.
- **Speicherort:** Die Sortierung steht pro Ordner in `.lichtkasten` (JSON, versteckt, laut Grundlagen-Plan). In einem schreibgeschützten Ordner gilt sie nur für die Sitzung. Die Voreinstellung lautet „Name“.
- Ohne Aufnahmedatum zählt die mtime. Auswahl und Fokus bleiben beim Umsortieren erhalten.
- **Betroffene Dateien:** `src/lib/folder/sort.ts` (rein, getestet), [+page.svelte](../../src/routes/+page.svelte), [menu.rs](../../src-tauri/src/menu.rs).

**#17 Suchleiste**
- **Platz:** ein Feld in der Kopfzeile. ⌘F setzt den Fokus hinein, Esc leert es.
- **Filter** (beim Tippen, getestet):
  - Teil des Dateinamens.
  - Tag.
  - Datum als „2019“, „2019-07“ oder „2019-07-14“.
  - Mehrere Wörter müssen alle passen.
- **Datei:** `src/lib/folder/filter.ts`.
- **Leerer Treffer:** „Keine Fotos zu ‚xyz‘“ mit einem Button „Suche löschen“.
- **Zusammenspiel:** Sortierung und Filter wirken zusammen auf eine abgeleitete Liste. Auswahl, Einzelansicht und Diashow arbeiten auf dieser Liste.

**#14 Unterordner einbeziehen**
- **Schalter:** „Unterordner einbeziehen“ in der Kopfzeile, gemerkt pro Ordner in `.lichtkasten`.
- **Einlesen:** `scan_tree` in Rust geht rekursiv vor.
  - Symbolische Links werden nicht verfolgt, versteckte Ordner und Pakete (`.app`, `.photoslibrary`) übersprungen.
  - Die Ergebnisse kommen in Paketen über den Channel, mit Abbrechen.
- **Raster:** gruppiert nach Ordnern, mit einer Überschriftzeile je Ordner.
  - `gridLayout` und `visibleRows` in [layout.ts](../../src/lib/grid/layout.ts) lernen Zeilen unterschiedlicher Art (Überschrift oder Fotos). Die Tests werden erweitert, und das Raster bleibt virtuell.
  - `Entry` bekommt einen relativen Ordner `dir`. Alle Befehle nehmen dann Pfade statt Namen, das wird einmal umgestellt.
- **Überwachen:** Der Watcher (#11) beobachtet den Ordner rekursiv, solange der Schalter an ist.

## Etappe 2: Ordnen (#16, #27, #18, #19)

**#16 Tags**
- **Wo:** In der Infoleiste steht unter den Angaben „Tags“ als Feld mit Chips.
  - Eingabe mit Return. Vorschläge kommen aus den Tags im Index, über alle bekannten Ordner.
  - Ein Chip lässt sich mit ✕ oder ⌫ entfernen.
- **Mehrere Fotos:** Bei mehreren ausgewählten Fotos zeigt das Feld die gemeinsamen Tags. Hinzufügen und Entfernen gilt für alle.
- **Kontextmenü:** „Tags…“ setzt den Fokus in das Feld.
- **Rückgängig:** ⌘Z über den gemeinsamen Verlauf.
- **Speicherort:** in `dc:subject` (Baustein B). Gelesen wird auch aus fremden `stem.xmp`, wie bei den Sternen.
- **Schreibschutz:** In schreibgeschützten Ordnern ist das Feld gesperrt, mit Hinweis.

**#27 Umbenennen und Verschieben**
- **Umbenennen:**
  - „Umbenennen…“ im Menü „Datei“ und im Kontextmenü (ein Foto) öffnet ein Feld direkt unter dem Vorschaubild. Return übernimmt, Esc bricht ab.
  - Die Endung bleibt geschützt: Markiert ist nur der Stamm.
- **Verschieben:**
  - „Verschieben nach…“ öffnet die Ordnerwahl.
  - Alternativ zieht man Fotos auf einen Ordner in der Seitenleiste. Dafür werden die Pointer-Events von #10 wiederverwendet, denn HTML5-Drag wird von Tauri abgefangen.
- **Rückgängig:** ⌘Z. Die Begleitdatei zieht mit (Baustein C).

**#18 Ablage**
- **Ort:** eine einklappbare Leiste am unteren Rand mit kleinen Vorschaubildern.
- **Hinein:** Taste **A** (die Auswahl), Kontextmenü „In die Ablage“, Fotos nach unten ziehen.
- **Heraus:** ✕ am Bild oder „Ablage leeren“.
- **Speicherort:** nur die Pfade, unter `tray` in `state.json` (entschieden). Fehlende Dateien erscheinen als „nicht gefunden“.
- **Aktionen:** „In Album legen“ (#19), „Exportieren“ (#25), „Diashow“ (#26). Sie werden verdrahtet, sobald es die Ziele gibt.

**#19 Alben**
- **Seitenleiste:** ein Abschnitt „Alben“, aufgebaut aus dem Index.
  - Ein Klick zeigt die Fotos des Albums im Raster, aus allen bekannten Ordnern, mit Ordnerüberschriften wie bei #14.
- **Bedienung:**
  - Anlegen über „Neues Album…“ (Name).
  - Umbenennen und Auflösen per Kontextmenü.
  - Hinzufügen aus Auswahl oder Ablage, Entfernen im Album.
- **Speicherort:** nur die Mitgliedschaft im Sidecar jedes Fotos, als `lichtkasten:albums` mit ID (UUID) und Name.
  - Umbenennen schreibt alle Sidecars des Albums neu, mit Fortschritt.
  - Auflösen entfernt die Einträge und löscht keine Fotos.
- **Album ohne Sidecar-Eintrag:** Ein frisch angelegtes, leeres Album steht bis zum ersten Foto unter `albums` in `state.json`.
- **README:** nennt die Einschränkung „nur bekannte Ordner“.

## Etappe 3: Bearbeiten (#20, #21, #22, #23)

**#20 Grundlage**
- **Einstieg:** Der Button „Bearbeiten“ in der Leiste der Einzelansicht und ⌘E schalten in den Bearbeiten-Modus, ebenso das Kontextmenü.
- **Aufbau:** Rechts steht eine Werkzeugleiste anstelle der Infoleiste. Oben sind „Fertig“ und „Abbrechen“.
- **Drehen:** ⌘R, 90° nach rechts, und ⌥⌘R, nach links. Das geht auch im Raster ohne Modus, für alle ausgewählten Fotos.
- **Zuschneiden:**
  - Ein Rahmen mit Griffen.
  - Seitenverhältnisse: Frei, Original, 1:1, 4:3, 3:2, 16:9, jeweils hoch und quer.
  - Gerade richten mit einem Regler von ±45° und einem Drittel-Raster beim Ziehen.
- **Speichern:** Das Rezept wird beim Klick auf „Fertig“ in den Sidecar geschrieben (Baustein B und D).
- **Rückgängig:** ⌘Z und ⇧⌘Z innerhalb des Modus, außerhalb als ein Schritt im gemeinsamen Verlauf. „Auf Original zurücksetzen“ entfernt das Rezept.
- **Anzeige:** Bearbeitete Fotos haben im Raster ein kleines Zeichen.
- **Schreibschutz:** In schreibgeschützten Ordnern ist der Button gesperrt, mit Hinweis.

**#21 Licht und Farbe**
- **Automatisch:** „Automatisch verbessern“ als ein Klick (`autoAdjustmentFilters`, ohne rote Augen).
- **Regler:**
  - Helligkeit (Exposure)
  - Lichter
  - Schatten (`CIHighlightShadowAdjust`)
  - Kontrast und Sättigung (`CIColorControls`)
  - Wärme (`CITemperatureAndTint`)
- **Doppelklick** auf einen Regler setzt ihn zurück.

**#22 Schwarzweiß, Sepia, Schärfen**
- „Schwarzweiß“ und „Sepia“ als Schalter, Sepia mit Stärke.
- Dazu ein Regler „Schärfen“.

**#23 Rote Augen**
- **Automatisch:** „Rote Augen automatisch“ (`autoAdjustmentFilters` mit `redEye`).
- **Manuell:** mit dem Werkzeug „Rote Augen“. Ein Klick auf ein Auge legt dort einen Kreis an; Core Image korrigiert die Stelle über `CIRedEyeCorrection` bzw. eine Maske um den Punkt.
- Beides steht im Rezept.

## Etappe 4: Ausgeben (#24, #25, #15, #26)

**#24 Als Kopie speichern**
- **Befehl:** „Als Kopie speichern“ (⇧⌘S) bei einem bearbeiteten Foto.
- **Datei:** `bild (bearbeitet).jpg` neben dem Original, bei Bedarf `(bearbeitet 2)`. Ein vorhandener Name wird nie überschrieben.
- **Inhalt:** Format und Qualität wie das Original, EXIF übernommen, die Ausrichtung zurückgesetzt. Geschrieben wird mit `CGImageDestination`.
- **Bestätigung:** Ein Hinweis mit dem Namen und „Im Finder zeigen“.

**#25 Exportieren**
- **Ablauf:** „Exportieren…“ (⇧⌘E) für Auswahl, Ablage oder Album öffnet einen Dialog.
- **Optionen im Dialog:**
  - Größe: Original oder lange Kante 1024/2048/4096/eigene.
  - Format: JPEG, HEIC, PNG.
  - Qualität: ein Regler, Voreinstellung 85 %.
  - „Ort entfernen“.
  - Zielordner.
- **Verarbeitung:** Bearbeitungen werden angewandt, Konflikte bekommen neue Namen. Es gibt Fortschritt und Abbrechen. Die Bestätigung nennt den Ordner und bietet „Im Finder zeigen“.
- **Voreinstellungen:** Die letzten Optionen werden in `settings` gemerkt.

**#15 Videos**
- **Auslieferung:** neues Schema `lk-video://` mit Range-Anfragen (206), aus der Datei gestreamt. Die CSP bekommt dafür `media-src lk-video:`.
- **Wiedergabe:** `<video>` mit eigener schlichter Steuerung.
  - Leertaste: Wiedergabe und Pause. Bisher schließt die Leertaste die Ansicht; bei Videos spielt sie, Esc schließt.
  - ←/→ blättert.
- **Nicht abspielbar** (z. B. AVI): ein Hinweis mit „Mit Standardprogramm öffnen“ (#38).

**#26 Diashow**
- **Start:** „Diashow“ (⌥⌘P) für Ordner, Auswahl, Ablage oder Album; die Liste ist gefiltert und sortiert.
- **Darstellung:** Vollbild über das Tauri-Fenster und `setFullscreen`, mit Überblenden.
- **Bedienung:**
  - Intervall 3/5/10 s, in `settings` gemerkt.
  - ←/→ blättert, die Leertaste hält an, Esc beendet.
  - Videos laufen ganz durch.
- **Bearbeitungen** werden gezeigt (Baustein D).
- **Ruhezustand und Bildschirmschoner:** während der Diashow aus, über `NSProcessInfo beginActivityWithOptions` (`IdleDisplaySleepDisabled`).

---

## Reihenfolge der Arbeit

1. Bausteine A, B und E.
2. Etappe 1: #13, #17, #14.
3. Etappe 2: #16, #27 (Baustein C), #18, #19.
4. Etappe 3: Baustein D, dann #20, #21, #22, #23.
5. Etappe 4: #24, #25, #15, #26.

**Commits:** je Ticket mehrere, `[#N] type(scope): …`, Doku im selben oder im nächsten Commit. Gepusht wird nach jedem Ticket. `Closes` setze ich nicht: Die Tickets schließe ich nach deinem Test per `gh`.

**Abweichungen:**
- Kleine Abweichungen entscheide ich selbst, z. B. Tastenkürzel, wenn eins kollidiert. Ich nenne sie im Abschlussbericht.
- Grundsätzliches lege ich dir vor, statt durchzubauen: wenn sich etwa der Index als zu langsam erweist oder Core Image ein Kriterium nicht schafft.

## Abhängigkeiten (je mit `check-licenses.sh` und `make-notices.sh`)

- `rusqlite` mit `bundled` (MIT, SQLite gemeinfrei)
- `objc2-core-image` (MIT/Apache/Zlib)
- weitere Features von `objc2-foundation` und `objc2-av-foundation`, wo nötig
- `uuid` (MIT/Apache) für Album-IDs

## Prüfung

**Je Ticket:**
- `cargo clippy --all-targets`, `cargo test`, `npm run check`, `npm test`.
- Neue reine Funktionen bekommen Tests:
  - `sort.ts`, `filter.ts`, das Layout mit Überschriften
  - XMP-Felder (Bag, CDATA, Rundlauf) und das Rezept
  - Namenskonflikte, Range-Anfragen
  - Index-Neuaufbau

**Messpunkt:** ein synthetischer Ordner mit 50.000 Dateien.
- Erstes Bild in unter 0,5 s.
- Sortieren und Filtern ohne spürbare Verzögerung.
- Zieht man einen Regler bei 12 MP, folgt die Vorschau flüssig.

**Selbst:** Dev-Build mit Screenshots je Etappe; die Store-Dateien sichere ich vorher und stelle sie danach wieder her.

**Am Ende mit dir:** ein Bundle und eine Testliste je Ticket. Danach schließe ich die Tickets.

## Doku
- **README:** Abschnitte zu Sortieren und Suchen, Unterordnern, Tags, Umbenennen und Verschieben, Ablage, Alben (mit Einschränkung), Bearbeiten, Als Kopie speichern, Exportieren, Videos, Diashow. Dazu das Sidecar-Format um Tags, Alben und Rezept erweitert und ein Hinweis zum Index unter „Privacy“.
- **docs/entwicklung.md:** Index, Render-Weg, Schemas, Dateibefehle.
- **docs/sprache.md:** alle neuen Begriffe.
- **grundlagen.md:** Verweis auf den neuen Plan.

## Deploy

Keiner, bis du ein Release möchtest. Am Ende biete ich es einmal an.
