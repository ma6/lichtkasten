# #8 Aufnahmedaten, #10 Seitenleiste, #11 Ordner überwachen, #12 Sterne

## Context

Die Einzelansicht (#7) steht. Als Nächstes kommen die vier offenen Tickets
mit prio-a, in dieser Reihenfolge und unter einem Plan:

- **#8:** Aufnahmedaten zum Foto zeigen.
- **#10:** Ordner merken und zusammen mit den zuletzt geöffneten in der Seitenleiste zeigen.
- **#11:** Änderungen aus dem Finder ohne Neuladen übernehmen.
- **#12:** Sterne vergeben, gespeichert in Begleitdateien neben den Fotos.

Der Plan wird als `docs/plaene/info-ordner-sterne.md` abgelegt und in den
vier Tickets verlinkt. Jedes Ticket bekommt eigene Commits und wird
gepusht. Am Ende kommt **ein** Bundle, mit dem du alle vier testest.
Geschlossen werden die Tickets erst nach deinem Test.

Eine Abweichung vom Ticket, die ich vorschlage: Sterne lassen sich mit ⌘Z
widerrufen, wie in Apple Fotos.

---

## #8 Aufnahmedaten in der Einzelansicht

- **Rust**
  - `ImageBackend::info(path) -> PhotoInfo` in [thumbs/backend.rs](../../src-tauri/src/thumbs/backend.rs) und [macos.rs](../../src-tauri/src/thumbs/macos.rs).
  - Gelesen wird mit `properties_at_index`, so wie es `size()` schon tut. Die Werte kommen aus `{TIFF}` (Make, Model), `{Exif}` (DateTimeOriginal, OffsetTimeOriginal, FNumber, ExposureTime, ISOSpeedRatings, FocalLength, FocalLenIn35mmFilm, LensModel), `{ExifAux}` (Objektiv als Ersatz) und `{GPS}` (Breite und Länge mit Ref).
  - Maße liefert `size()`, die Dateigröße `fs::metadata`.
  - Alle Felder sind `Option`. Was fehlt, fehlt auch in der Anzeige.
  - Neuer Befehl `photo_info(path)` in [thumbs/mod.rs](../../src-tauri/src/thumbs/mod.rs), außerhalb des Main-Threads, neben `photo_size`.
  - Bei Videos zeigt die Leiste nur Dateigröße und Änderungsdatum.
- **Anzeige: neue Komponente `PhotoInfo.svelte`**
  - Eine Leiste rechts in [SingleView.svelte](../../src/lib/components/SingleView.svelte). Das Foto wird schmaler, nichts liegt darüber.
  - Ein- und ausblenden mit **⌘I** und im Menü „Darstellung“ über „Informationen einblenden“ bzw. „ausblenden“ ([menu.rs](../../src-tauri/src/menu.rs), Ereignis `menu://info`). Der Zustand wird als Einstellung `showInfo` gespeichert ([settings.svelte.ts](../../src/lib/settings.svelte.ts)).
  - Oben stehen die verständlichen Angaben: Datum und Uhrzeit, Kamera, Objektiv, Maße mit Megapixeln, Dateigröße, Ort.
  - Darunter folgt aufklappbar „Details“ mit Blende, Belichtungszeit, ISO und Brennweite (mit Kleinbild-Entsprechung). „EXIF“ wird beim ersten Auftreten erklärt (docs/sprache.md).
  - Der Ort erscheint als Koordinaten. Die Karte ist #29; ein Link „In Karten öffnen“ kommt bewusst nicht, das wäre ein externer Dienst.
- **Formatierung:** Neu in [format.ts](../../src/lib/format.ts), mit Tests:
  - `formatDateTime`: Aufnahmezeit als Ortszeit, ohne Zeitzone umzurechnen
  - `formatAperture` („f/2,8“)
  - `formatExposure` („1/250 s“, „2 s“)
  - `formatFocalLength` („26 mm“)
  - `formatCoordinates` („52,5200° N, 13,4050° O“ bzw. „E“)
  - `formatMegapixels`

## #10 Seitenleiste mit gemerkten und zuletzt geöffneten Ordnern

- **Rust: neues Modul `saved.rs`** nach dem Muster von [recent.rs](../../src-tauri/src/recent.rs)
  - Es speichert Pfade unter `savedFolders` in `state.json`, ohne Bookmarks.
  - Befehle: `saved_folders()` (mit `available`), `save_folder(path)`, `unsave_folder(path)`, `reorder_saved(paths)`.
  - Jede Änderung schickt `saved://changed` und baut das Menü neu.
- **Menü „Datei“:** neuer Eintrag „Ordner merken“ bzw. „Nicht mehr merken“
  - Er bezieht sich auf den Ordner, den der Inhalt gerade zeigt.
  - Er ist ausgegraut, solange kein Ordner offen ist.
  - Das Frontend meldet den Zustand über `set_photo_menu`, das um `folderSaved` erweitert wird.
- **Seitenleiste** ([+page.svelte](../../src/routes/+page.svelte), [FolderTree.svelte](../../src/lib/components/FolderTree.svelte), [tree.svelte.ts](../../src/lib/folder/tree.svelte.ts))
  - Zwei Abschnitte: „Gemerkte Ordner“ und „Zuletzt geöffnet“. Gemerkte Ordner erscheinen unter „Zuletzt geöffnet“ nicht noch einmal.
  - Jeder Abschnitt ist ein eigener ARIA-Baum mit mehreren Wurzeln. `tree.root` wird zu `roots`; `visibleNodes` und `keyAction` bleiben, gehen aber über mehrere Wurzeln. Die bisherigen Tests werden erweitert.
  - Der geöffnete Ordner ist aufgeklappt, die übrigen sind zugeklappt.
  - Ein Ordner, den es gerade nicht gibt (Platte nicht angeschlossen), steht ausgegraut mit „nicht verfügbar“ in der Liste und wird nicht gelöscht. Ein Klick zeigt den bekannten Hinweis „nicht gefunden“.
- **Kontextmenü:** natives Menü über `@tauri-apps/api/menu` (`Menu.popup`), keine neue Abhängigkeit. Einträge:
  - „Ordner merken“ bzw. „Nicht mehr merken“
  - „Im Finder zeigen“ (opener `reveal`)
  - bei gemerkten Ordnern „Nach oben“ und „Nach unten“, auch für die Tastatur
- **Reihenfolge per Ziehen:**
  - Gezogen wird mit Pointer-Events. HTML5-Drag-and-drop geht nicht, weil Tauris Datei-Drop es im WebView abfängt.
  - Eine Linie zeigt, wohin der Ordner kommt.
  - Losgelassen wird `reorder_saved` aufgerufen.
- **Startbildschirm:** Die Liste „Zuletzt geöffnet“ bleibt, dazu kommen die gemerkten Ordner.

## #11 Ordner überwachen

- **Abhängigkeit:** `notify` 8 (CC0-1.0, FSEvents auf macOS). Sie muss `scripts/check-licenses.sh` bestehen, danach läuft `scripts/make-notices.sh`.
- **Rust: neues Modul `watch.rs`**
  - Ein `RecommendedWatcher` beobachtet die gemerkten Ordner rekursiv. Den gerade geöffneten Ordner beobachtet er nur, wenn er nicht schon in einem gemerkten liegt, und dann ohne Unterordner.
  - Befehl `watch_folder(path)`: das Frontend ruft ihn beim Öffnen auf. Ändert sich die Liste der gemerkten Ordner, wird die Beobachtung neu gesetzt.
  - Ereignisse werden gebündelt: gesammelt wird, bis 300 ms Ruhe herrscht, höchstens aber 1 s lang. Danach geht **ein** `fs://changed` mit den betroffenen Ordnern hinaus, ohne Doppelte. Beim Kopieren von 5.000 Dateien kommen so wenige Ereignisse an, und die Oberfläche bleibt bedienbar.
  - Ein fehlender Ordner (Platte abgezogen) wird übersprungen und beim nächsten Öffnen wieder beobachtet.
- **Frontend**
  - **Geöffneter Ordner betroffen:** `refreshFolder()` in [folder.svelte.ts](../../src/lib/folder/folder.svelte.ts) liest ihn still neu ein, mit `scan_folder` und ohne Ladezustand. Danach wird die Liste verglichen:
    - Neue Fotos erscheinen, gelöschte verschwinden. Die Auswahl bleibt erhalten; dafür sorgt `afterRemoval` aus [selection.ts](../../src/lib/grid/selection.ts).
    - Es läuft höchstens ein Neueinlesen zugleich, weitere Anstöße werden zusammengefasst.
  - **Geänderte Dateien:** Sie haben ein neues `modified`, also eine neue URL. Damit kommen Vorschaubild und große Ansicht neu; der Cache-Schlüssel enthält die mtime schon.
  - **Ordnerbaum:** Bei betroffenen Ordnern werden die Unterordner neu gelesen (`list_subfolders`), dazu `refreshStats`.
  - **Einzelansicht:** Ist das gezeigte Foto verschwunden, springt sie zum nächsten oder schließt sich, wie beim Papierkorb.
- **Begleitdateien:** Ändert ein anderes Programm ein Sidecar, löst das ebenfalls ein Neueinlesen aus. Sobald #12 die Sterne beim Einlesen mitliest, sind auch sie damit aktuell. Getestet wird das am Ende von #12.
- **Index:** Es gibt noch keinen. „Index auffrischen“ entfällt, bis er kommt (Plan grundlagen.md, Abschnitt 4).

## #12 Sterne in XMP-Begleitdateien

- **Abhängigkeit:** `quick-xml` (MIT), mit Lizenzprüfung.
- **Rust: neues Modul `xmp.rs`, rein und ohne Dateizugriff**
  - `read_rating(&[u8]) -> Option<i8>` liest `xmp:Rating` als Attribut oder als Element.
  - `with_rating(&[u8], Option<u8>) -> Vec<u8>` liest Ereignis für Ereignis und schreibt alles unverändert weiter. Geändert wird nur der Wert:
    - Fehlt das Feld, kommt es als Attribut an die erste `rdf:Description`, bei Bedarf mit `xmlns:xmp`.
    - `None` (0 Sterne) entfernt das Feld.
  - `new_sidecar(rating)` erzeugt eine minimale Datei mit `x:xmpmeta`, `rdf:RDF` und `rdf:Description`.
  - Rundlauf-Tests mit echten Beispielen von Lightroom, darktable, digiKam und Capture One (selbst geschrieben, keine fremden Dateien): Unbekanntes bleibt Byte für Byte erhalten, auch `xpacket` und Kommentare.
  - `-1` (in Lightroom „abgelehnt“) zeigt Lichtkasten wie 0 und lässt es stehen, solange niemand die Sterne ändert.
- **Rust: neues Modul `sidecar.rs`**
  - **Lesen:** `rating_of(dir, name)` nimmt `name.xmp`, sonst `stem.xmp`.
  - **Schreiben:** Befehl `set_rating(folder, names, rating)`. Für jedes Foto:
    - Ein vorhandenes eigenes Sidecar wird geändert.
    - Gibt es nur ein fremdes `stem.xmp`, wird dessen Inhalt nach `name.xmp` übernommen und dort geändert. So gehen dessen Tags nicht verloren; das fremde Sidecar selbst bleibt unberührt.
    - Gibt es gar keins, entsteht `name.xmp`, aber nur, wenn der Wert nicht 0 ist.
    - Geschrieben wird atomar: eine temporäre Datei im selben Ordner, dann umbenennen. Ist das Ergebnis byteweise gleich, wird die Datei nicht angefasst.
    - Das Original wird nie geöffnet.
  - **Ergebnis:** je Foto `ok` oder ein Fehler (`readOnly`, `notFound`, `other`). Scheitert der erste Schreibvorgang an fehlenden Rechten, gilt der Ordner ab da als schreibgeschützt.
- **Einlesen:** [folder.rs](../../src-tauri/src/folder.rs) `entry_for` liest bei `has_sidecar` die Sterne mit. `Entry` bekommt `rating: u8`. Gelesen werden nur vorhandene Sidecars, und davon gibt es wenige.
- **Bedienung**
  - **Tasten** 1–5 setzen die Sterne, 0 entfernt sie. Sie wirken im Raster auf alle ausgewählten Fotos, in der Einzelansicht auf das gezeigte.
  - **Raster:** Bewertete Fotos zeigen unten rechts kleine Sterne. Fährt der Zeiger über eine Zelle, erscheint eine Reihe von fünf Sternen zum Anklicken. Ein Klick gilt der Auswahl, wenn die Zelle dazugehört, sonst nur diesem Foto. Ein Klick auf den gesetzten Stern nimmt ihn weg.
  - **Einzelansicht:** fünf Sterne in der Leiste oben.
  - **⌘Z** nimmt die letzte Sternänderung zurück.
    - Dafür kommt im Frontend eine gemeinsame Rückgängig-Liste dazu: Schritte „Papierkorb“ (ruft `undo_trash`) und „Sterne“ (die vorherigen Werte je Foto).
    - ⌘Z nimmt immer den jüngsten Schritt.
  - **Zugänglichkeit:** Die Sterne sind eine Gruppe von Radio-Buttons mit Namen („3 von 5 Sternen“). Jede Änderung wird angesagt.
- **Schreibgeschützter Ordner:** Die Sterne sind gesperrt. Die Tasten zeigen den bestehenden ruhigen Hinweis aus `folder.readOnly`, der schon den nächsten Schritt nennt.
- **Schreibfehler** (Karte gezogen):
  - Die Zelle behält den neuen Wert mit einem Warnzeichen.
  - Ein Hinweis bietet „Erneut versuchen“ und „Verwerfen“ an. „Verwerfen“ liest den Wert wieder aus der Datei.
  - Die offenen Änderungen stehen in `folder.pending`.
- **Doku:**
  - README: Abschnitt „Sidecar files“ mit dem Format, Beispiel, Verhalten bei `bild.xmp` und dem Hinweis, dass Lightroom und digiKam die Sterne lesen.
  - [docs/entwicklung.md](../entwicklung.md) und [docs/sprache.md](../sprache.md): „Sterne“ und „Begleitdatei“ stehen dort schon.

---

## Commits

Jeweils `[#N] type(scope): …`. `Closes` setze ich nicht, die Tickets
schließe ich nach deinem Test per `gh`.

- **Plan:** `[#8] docs(plan): plan info panel, saved folders, watching and stars`
- **#8:**
  1. `feat(view): read the details of a photo`
  2. `feat(view): show the details beside the photo`
  3. `docs(view): …`
- **#10:**
  1. `feat(sidebar): save folders`
  2. `feat(sidebar): saved and recent folders with their trees`
  3. `feat(sidebar): reorder saved folders`
  4. `docs(sidebar): …`
- **#11:**
  1. `chore(deps): add notify`
  2. `feat(watch): notice changes in the Finder`
  3. `docs(watch): …`
- **#12:**
  1. `chore(deps): add quick-xml`
  2. `feat(stars): read and write xmp:Rating`
  3. `feat(stars): rate photos in the grid and the single view`
  4. `docs(stars): …`

## Prüfung

- **Tests**
  - **Rust:**
    - `info()` mit von `sips` erzeugten Bildern samt EXIF-Block (wie `with_orientation_6`) und mit fehlenden Werten
    - `saved.rs` (Hinzufügen, Entfernen, Reihenfolge)
    - `xmp.rs` Rundläufe
    - `sidecar.rs`: eigenes, fremdes, keins, schreibgeschützt, unverändert heißt nicht angefasst
    - Bündelung in `watch.rs` als reine Funktion
  - **Vitest:** Formatierer, Baum mit mehreren Wurzeln, Vergleich beim Neueinlesen, Rückgängig-Liste.
  - Dazu `cargo clippy --all-targets`, `cargo test`, `npm run check`, `npm test`, Lizenzprüfung.
- **Selbst:**
  - Dev-Build mit `--view` und Screenshots: Infoleiste, Seitenleiste, Sterne im Raster.
  - Für #11 lege ich während des Laufs Dateien im Testordner an und lösche sie wieder, dann folgt ein Screenshot.
- **Mit dir, im Bundle, alle vier zusammen:**
  - **#8:** ⌘I, Aufnahmedaten echter Fotos mit GPS, Details aufklappen.
  - **#10:** Merken, Kontextmenü, Ziehen, abgezogene Platte.
  - **#11:** im Finder kopieren, umbenennen und löschen, während Lichtkasten offen ist.
  - **#12:** Sterne mit Tasten und Klick, mehrere Fotos, ⌘Z, Sterne in Lightroom oder digiKam sichtbar (falls vorhanden), schreibgeschützte Karte.

## Deploy

Keiner, bis du ein Release möchtest.
