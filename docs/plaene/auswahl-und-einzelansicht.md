# #35 Finder-Dienst, #37 Mehrfachauswahl, #7 Einzelansicht

## Context

Nach Raster (#6) und Papierkorb (#36) kommen drei Tickets dran:
- **#35:** Ordner per Rechtsklick im Finder öffnen. Der Finder zeigt bei Ordnern kein „Öffnen mit“, deshalb wird das ein Dienst.
- **#37:** mehrere Fotos auswählen und zusammen in den Papierkorb legen.
- **#7:** ein Foto groß ansehen und durch den Ordner blättern.

Reihenfolge: zuerst #35, weil es klein ist und nur Rust betrifft. Dann #37,
weil die Auswahl die Grundlage ist, auf der auch die Einzelansicht arbeitet.
Zum Schluss #7, das größte der drei. Jedes Ticket wird für sich fertig,
getestet und geschlossen.

Dieser Plan umfasst drei Tickets und liegt deshalb hier als
`docs/plaene/auswahl-und-einzelansicht.md`, verlinkt in den
Tickets.

## #35 „In Lichtkasten öffnen“ im Finder

- **[Info.plist](../../src-tauri/Info.plist):** `NSServices` mit einem Eintrag:
  - `NSMenuItem`: „In Lichtkasten öffnen“ (de) bzw. „Open in Lichtkasten“, übersetzt über `ServicesMenu.strings` je `.lproj`, eingebunden über `bundle.macOS.files` wie `InfoPlist.strings`.
  - `NSMessage`: `openFolder`
  - `NSSendFileTypes`: nur `public.folder`. Bei Bildern gibt es schon „Öffnen mit“, so erscheint nichts doppelt.
  - `NSRequiredContext`: damit macOS den Dienst ohne Umweg über die Systemeinstellungen anzeigt.
- **Rust: neues Modul `src-tauri/src/services.rs`, nur für macOS**
  - Eine kleine Objective-C-Klasse mit `objc2::define_class!` und der Methode `openFolder:userData:error:`. Sie liest die Datei-URLs aus dem `NSPasteboard`.
  - In `setup` wird sie mit `NSApplication::setServicesProvider` angemeldet.
  - Die Pfade gehen in denselben Weg wie `RunEvent::Opened`. Dafür wird das Einreihen aus dem `Opened`-Handler zu `receive_paths(app, paths)`. Beim Kaltstart greift damit die Warteschlange `early_open` aus #5.
- **Abhängigkeiten:** `objc2-app-kit` steht schon im Lockfile (über tao) und bekommt die Features `NSApplication` und `NSPasteboard`. Es kommt kein neuer Crate dazu.
- **Doku:** README („Open a folder“: Rechtsklick › Dienste bzw. Schnellaktionen › In Lichtkasten öffnen), [docs/entwicklung.md](../entwicklung.md) im Absatz „Von außen öffnen“.
- **Test:** Den Dienst kann nur die installierte bzw. registrierte App anbieten, und ich kann den Finder nicht bedienen. Ich prüfe mit `plutil`, dass der Eintrag im Bundle steht. Den Rechtsklick und den Kaltstart prüfst du.

## #37 Mehrere Fotos auswählen

- **Modell in [folder.svelte.ts](../../src/lib/folder/folder.svelte.ts):**
  - `folder.selected` bleibt das aktuelle Foto. Daran hängen Tastaturfokus, `aria-activedescendant` und die Einzelansicht.
  - Neu ist `folder.selection`, die Menge aller ausgewählten Namen (sie enthält immer `selected`), dazu `anchor` für ⇧-Bereiche.
- **Reine Funktionen in `src/lib/grid/selection.ts`, mit Tests:**
  - **Klick:** nur dieses Foto auswählen.
  - **⌘-Klick:** dieses Foto hinzunehmen oder herausnehmen.
  - **⇧-Klick:** den Bereich vom Anker bis hierher auswählen.
  - **⇧-Pfeiltasten:** den Bereich mitziehen.
  - **⌘A:** alle auswählen.
  - **Klick auf leere Fläche:** die Auswahl aufheben.
- **Raster ([PhotoGrid.svelte](../../src/lib/components/PhotoGrid.svelte)):**
  - `aria-multiselectable="true"`, und `aria-selected` an jeder Zelle.
  - Alle ausgewählten Fotos bekommen den Akzentrahmen, das aktuelle zusätzlich den Fokusring, wenn das Raster den Tastaturfokus hat.
- **⌘A:** Das vordefinierte „Alles auswählen“ markiert im WebView nur Text. Es wird deshalb ein eigener Menüeintrag, genauso wie „Widerrufen“ in #36: In einem Textfeld markiert er den Text (`execCommand("selectAll")`), sonst alle Fotos.
- **Papierkorb:**
  - `trash_photo` wird zu `trash_photos(folder, names)` und legt alle Fotos samt Sidecars als *einen* Rückgängig-Schritt ab.
  - `undo_trash` liefert alle Einträge zurück, und ⌘Z holt alle auf einmal.
  - Danach ist das Foto hinter dem letzten gelöschten ausgewählt.
- **Anzeige und Ansage:**
  - Im Kopf steht bei mehr als einem Foto „3 von 120 ausgewählt“, und der Screenreader sagt das gebündelt an.
  - Die Hinweise haben Pluralformen: „3 Fotos liegen im Papierkorb.“ und „3 Fotos sind zurück.“

## #7 Einzelansicht

- **Wo:** im Hauptfenster, an Stelle des Rasters. Die Seitenleiste bleibt, wie in Apple Fotos. Das Grundprinzip bleibt gewahrt, denn es ist nur eine andere Ansicht desselben Ordners.
- **Öffnen und schließen:**
  - Doppelklick oder Return im Raster öffnet die Ansicht.
  - Esc, Leertaste oder der Button „Zurück“ schließen sie. Das Foto bleibt danach im Raster ausgewählt und sichtbar.
- **Neue Komponente `src/lib/components/SingleView.svelte`**
  - **Oben eine schmale Leiste:** „‹ Zurück“, Dateiname, „3 von 120“, Zoom-Buttons (−, Einpassen, +).
  - **Seitlich:** Pfeile, die beim Überfahren erscheinen.
  - **←/→** blättern in der Reihenfolge des Rasters. Die Nachbarn werden vorgeladen (`new Image()`).
  - Der zugängliche Name ist „IMG_0042.jpg, 3 von 120“, und jeder Wechsel wird angesagt.
  - ⌘⌫ wirkt auf das gezeigte Foto. Danach kommt das nächste, oder die Ansicht schließt, wenn der Ordner leer ist.
- **Zoom:**
  - **Voreinstellung „Einpassen“.**
  - **Doppelklick** wechselt zwischen Einpassen und 100 %.
  - **⌘+ und ⌘−** zoomen in Stufen (25 % bis 400 %), **⌘0** zeigt 100 %, **⌘9** passt ein, wie in Vorschau.
  - **Trackpad:** Die Zoom-Geste läuft über `gesturechange` bzw. `wheel` mit `ctrlKey`.
  - **Verschieben:** Ist das Foto größer als das Fenster, lässt es sich ziehen.
  - Die Zoomstufen rechnet eine reine Funktion in `src/lib/grid/zoom.ts` aus, mit Tests.
- **Menü:** Unter Darstellung kommen „Vergrößern“ (⌘+), „Verkleinern“ (⌘−), „Originalgröße“ (⌘0) und „Einpassen“ (⌘9) dazu. Im Raster ändern ⌘+ und ⌘− die Größe der Vorschaubilder; das war bei #6 noch offen und kostet hier nichts extra.
- **Bilder ausliefern: neues Schema `lk-image://localhost/<Pfad>?m=<mtime>&s=screen|full`**
  - **JPEG, PNG, GIF, WebP:** Die Originaldatei geht unverändert an WebKit. Das geht schnell, ist voll aufgelöst und dreht nach EXIF (`image-orientation: from-image`).
  - **HEIC, TIFF, RAW und die übrigen Formate:** ImageIO erzeugt ein JPEG.
    - `s=screen`: lange Kante gleich Bildschirm mal Pixeldichte, die das Frontend mitschickt.
    - `s=full`: volle Größe, erst beim Zoom auf 100 %.
    - Gespeichert wird das im bestehenden Cache, mit der Größe im Schlüssel. Das sind im Cache neue Größenstufen neben 320 und 640.
  - `ImageBackend` bekommt dafür `rendition(path, max_px)`. Das ist dieselbe ImageIO-Funktion wie für Vorschaubilder, nur immer aus dem ganzen Bild (`FromImageAlways`).
  - Diese Aufträge laufen außerhalb der Warteschlange der Vorschaubilder, damit das große Bild nicht hinter dem Raster wartet.
  - Die CSP bekommt `lk-image:` dazu.
- **Videos:** Gezeigt wird das große Standbild (640) mit dem Abspielzeichen. Abspielen ist #15.

## Commits (je Ticket, `Closes` erst nach deinem Test)

- **#35:**
  1. `feat(open): open folders from the Finder's context menu`: Plist, Strings, services.rs, `receive_paths`
  2. `docs(open): …`
- **#37:**
  1. `feat(grid): select several photos`: Modell, selection.ts, Raster, ⌘A
  2. `feat(trash): move several photos to the Trash at once`
  3. `docs(grid): …`
- **#7:**
  1. `feat(view): deliver photos at screen size over lk-image`: Rust, CSP
  2. `feat(view): show one photo large and leaf through the folder`: Komponente, Blättern
  3. `feat(view): zoom and pan`: zoom.ts, Menü, Gesten, ⌘± im Raster
  4. `docs(view): …`


## Prüfung

- **Tests:**
  - Rust: Plist-Eintrag des Dienstes, `trash_photos` mit mehreren Fotos und einem Schritt, Auslieferung von `lk-image` (Original bei JPEG, Umwandlung bei HEIC, `s=full`).
  - Vitest: `selection.ts` (alle Klick- und Tastenfälle), `zoom.ts`, Entfernen und Einfügen mehrerer Fotos.
  - `npm test`, `npm run check`, `cargo test` und `cargo clippy`.
- **Selbst:**
  - Ich öffne den Dev-Build mit einem Foto als Argument und mache Screenshots des Fensters, wie bei #6.
  - Die Einzelansicht prüfe ich über einen Debug-Schalter: Ein Pfad-Argument mit `--view` öffnet sie direkt. Er gilt nur im Debug-Build.
- **Mit dir, im Bundle, je Ticket:**
  - **#35:** Rechtsklick auf einen Ordner, einmal bei laufender und einmal bei beendeter App.
  - **#37:** ⌘-Klick, ⇧-Klick, ⌘A, mehrere in den Papierkorb legen, ⌘Z.
  - **#7:** Doppelklick und Return, Blättern, Zoom mit Tasten und Trackpad, Verschieben, Esc, HEIC und RAW.

## Deploy

Keiner.
