# prio-a nach 0.2.0: #80, #81, #82, #83, #85, #86

## Ziel

Es sind sechs Tickets mit `prio-a` offen. Alle stammen aus der Liste mit dem Vorbild Apple Fotos: Bildunterschrift, Videos kürzen, Drucken, „An diesem Tag“, Ortsnamen sowie Live und Motion Photos. Ein gemeinsamer Plan deckt alle sechs ab, mit Abnahme und Test gesammelt am Ende. Nach der Umsetzung würde genug für ein Release 0.3.0 zusammenkommen. Das Release wird separat gefragt.

Entschieden: Ortsliste = **GeoNames cities1000** (Orte ab 1.000 Einwohnern, CC BY 4.0, etwa 10–15 MB mehr).

## Reihenfolge

Die Reihenfolge geht vom Kleinsten zum Größten, und Gemeinsames kommt zuerst.

1. **#80 Bildunterschrift**: legt das Muster „neues Feld im Sidecar, in Entry und in der Suche“ an.
2. **#83 An diesem Tag**: nur Frontend, nutzt die vorhandenen Zeitleisten-Daten.
3. **#85 Ortsnamen**: erweitert Suche, Infos und Karte (die Suche kennt dann auch Orte).
4. **#86 Live und Motion Photos**: berührt Scan, Index, Dateioperationen und Einzelansicht.
5. **#82 Drucken**
6. **#81 Videos kürzen**

Jedes Ticket bekommt eigene Commits `[#N] …`. Nur der letzte Commit eines Tickets trägt `Closes #N`. README, `docs/sprache.md` und `de.json`/`en.json` werden im selben Commit mitgezogen.

---

## #80 Bildunterschrift

**Format:** `dc:description` als `rdf:Alt` mit `xml:lang="x-default"`. Das ist das Standardfeld, das auch Lightroom, digiKam und Apple Fotos beim Import lesen. In `docs/plaene/grundlagen.md` §1 wird es neben `xmp:Rating` und `dc:subject` ergänzt.

- [src-tauri/src/xmp.rs](../../src-tauri/src/xmp.rs)
  - `Prop::Caption` (DC_NS, `description`) und ein neuer Fall `is_alt()`.
  - Lesen: `x-default`, sonst das erste `rdf:li`. Dazu `Fields.caption: Option<String>`.
  - Schreiben: Ein vorhandenes `x-default`-li wird ersetzt, andere Sprachen bleiben erhalten. Fehlt das Element, wird es wie die Bags am Ende der Description eingefügt. Ein leerer Text entfernt das Element.
  - Es gilt dasselbe Splice-Prinzip wie bei `with()`, mit Rundlauf-Tests gegen die vorhandenen Fixtures (LIGHTROOM, DARKTABLE).
- [src-tauri/src/sidecar.rs](../../src-tauri/src/sidecar.rs)
  - `Change::SetCaption { caption }`, `current()`, `is_empty()`.
  - `SidecarFields.caption`.
- [src-tauri/src/folder.rs](../../src-tauri/src/folder.rs): `Entry.caption` in `entry_for()`. Dadurch kommt das Feld automatisch auch in die Sammlungen (`entries_at`).
- Frontend
  - `Entry.caption?` in [src/lib/folder/folder.svelte.ts](../../src/lib/folder/folder.svelte.ts).
  - `setCaption()` mit Undo-Schritt `{ kind: "caption" }`, nach dem Muster der Tags (`setTagsLocally`, `remember`).
  - [src/lib/folder/filter.ts](../../src/lib/folder/filter.ts): Die Wörter der Bildunterschrift zählen bei `matches()` mit.
  - [PhotoInfo.svelte](../../src/lib/components/PhotoInfo.svelte): ein einzeiliges, mitwachsendes Feld unter den Tags. Es speichert bei Enter oder beim Verlassen, Esc verwirft. In schreibgeschützten Ordnern ist es gesperrt, mit demselben Hinweis wie bei den Tags.
  - [SingleView.svelte](../../src/lib/components/SingleView.svelte): Die Bildunterschrift steht unauffällig unter dem Foto, ein Klick setzt den Fokus ins Feld.
  - [Slideshow.svelte](../../src/lib/components/Slideshow.svelte): Ein Schalter „Bildunterschriften“ in den Steuerelementen blendet sie ein. Er wird in den Einstellungen gemerkt und ist standardmäßig an.
- Umbenennen, Verschieben, Kopieren und Einsortieren nehmen das Sidecar schon mit. Das wird nur durch Tests belegt, nicht neu gebaut.

## #83 An diesem Tag

- [src/lib/timeline.ts](../../src/lib/timeline.ts): eine reine Funktion `onThisDay(entries, today)`.
  - Sie sucht Einträge mit `taken`, deren Monat und Tag gleich heute sind und deren Jahr früher liegt.
  - Ergebnis sind Gruppen nach Jahr, das neueste zuerst.
  - Für den 29. Februar zeigt sie in Nicht-Schaltjahren am 28. Februar die Fotos vom 29. mit.
  - Fotos ohne Aufnahmedatum (nur mtime) zählen nicht.
- Zeitleiste in [src/routes/+page.svelte](../../src/routes/+page.svelte): ein Abschnitt über dem Raster.
  - Überschrift „An diesem Tag“, darunter je Jahr eine Zeile „vor 3 Jahren · 2023“ mit einem waagerechten Streifen Vorschaubilder.
  - Erscheint nur, wenn es Treffer gibt. Einklappen per Pfeil, gemerkt in den Einstellungen.
  - Das Datum wird beim Öffnen der Zeitleiste und um Mitternacht neu bestimmt.
- Ein Klick öffnet die Einzelansicht mit allen Treffern aller Jahre als Nachbarn. Das läuft über eine Sammlung wie bei Karte und Personen ([collections.rs](../../src-tauri/src/collections.rs)-Muster mit Pfadnamen) oder rein im Frontend, falls die Zeitleisten-Einträge schon vorliegen. Bevorzugt ist das Frontend: keine neue Rust-Funktion.

## #85 Ortsnamen

- **Daten:** `scripts/make-places.sh` lädt GeoNames herunter (`cities1000.zip`, `admin1CodesASCII.txt`, `countryInfo.txt`, `alternateNamesV2` gefiltert auf `de`/`en`).
  - Es schreibt eine kompakte Datei `src-tauri/resources/places.bin`.
  - Pro Ort: lat/lon als i32 (1e-5°), dazu Verweise auf Name (de, en) und Region. Namen dedupliziert, Länder als ISO-Code. Die Ländernamen kommen im Frontend aus `Intl.DisplayNames`.
  - Die Datei wird eingecheckt (etwa 5–8 MB unkomprimiert erwartet), damit Builds ohne Netz gehen. Das Skript und der Datenstand stehen in [entwicklung.md](../entwicklung.md).
- **Rust** `src-tauri/src/places.rs`
  - Lädt die Datei beim ersten Bedarf, mit einem Raster-Index (1°-Zellen) für die Suche nach dem nächsten Ort.
  - Liegt kein Ort innerhalb von 30 km, gibt es nur Region und Land, auf See nur das Land oder nichts.
  - `place_at(lat, lon) -> Option<Place { city_de, city_en, region, country }>`.
  - Die Datei wird in `tauri.conf.json` unter `bundle.resources` eingetragen.
- **Kein Index-Schema-Wechsel:** lat/lon liegen schon im Index. Der Ort wird beim Ausliefern berechnet (Mikrosekunden) und nie gespeichert. Damit gilt „nur im Cache, nichts in Dateien“ sogar strenger.
  - `index::Taken` (Update an das Raster) bekommt `place`. Gesucht wird damit über beide Sprachen: „Lissabon“ und „Lisbon“ finden dasselbe.
  - `timeline_entries`, `map_points` und die Sammlungen füllen `Entry.place` aus `photos_under`.
- **Frontend**
  - `filter.ts` durchsucht `place`.
  - PhotoInfo zeigt in der Zeile „Ort“ den Namen über den Koordinaten.
  - [MapView.svelte](../../src/lib/components/MapView.svelte): Bei einer Gruppe steht der häufigste Ort der Gruppe im Titel bzw. Tooltip.
- **Lizenz:** CC BY 4.0 ist Datenlizenz, nicht Code, und wird deshalb nicht von `check-licenses.sh` erfasst. Die Nennung „Ortsnamen: GeoNames, CC BY 4.0“ kommt in README (Privacy und Credits), in `THIRD-PARTY-NOTICES` (von Hand ergänzt, wenn `make-notices.sh` keine Daten kennt) und in den Über-Dialog.

## #86 Live Photos und Motion Photos

**Schritt 0, Bestandsaufnahme (erledigt, aus dem Code von 0.2.0):**
- Raster: Ein Live Photo erschien als zwei Einträge, Foto und MOV mit Play-Dreieck; ein Motion Photo als gewöhnliches JPEG.
- Einzelansicht: Das MOV spielte als eigenes Video, das Video im Motion Photo war nicht erreichbar.
- Einsortieren: Foto und MOV bekamen schon denselben neuen Namen (`groups_in`); bei Namen nach Datum ging das `.MP` im Namen verloren.
- Umbenennen, Verschieben, Kopieren, Papierkorb: nur die gewählte Datei mit ihren Sidecars, das MOV blieb liegen. Bei `IMG_1.xmp` galt der Stamm als geteilt, Lightrooms Sidecar blieb also auch liegen.
- Export und Herausziehen: nur das Foto, daran ändert sich nichts.

**Ursprünglicher Plan zur Bestandsaufnahme:** Raster, Einzelansicht, Einsortieren, Umbenennen, Verschieben, Papierkorb und Export werden heute mit einem echten iPhone-Paar (HEIC+MOV) und einer Pixel-`.MP.jpg` geprüft. Das Ergebnis kommt als Abschnitt in `docs/plaene/prio-a-0.3.md`, bevor gebaut wird. Bekannt ist schon:
- Einsortieren gruppiert Live Photos bereits nach Namensstamm ([intake/run.rs](../../src-tauri/src/intake/run.rs) `groups_in`).
- Das Raster zeigt beide Dateien eines Live Photos.
- Videos haben keine Sidecars.

- **Live Photo (Paar):** Ein Bild und ein Video mit gleichem Namensstamm (ohne Rücksicht auf Groß- und Kleinschreibung) im selben Ordner bilden ein Paar.
  - [folder.rs](../../src-tauri/src/folder.rs) `scan_dir` und `entries_at`: Das Bild bekommt `Entry.motion = Some("IMG_1.MOV")`, der MOV-Eintrag entfällt. Dasselbe gilt in `photos_under` und `timeline_entries`.
  - Für ein Video ohne gleichnamiges Bild ändert sich nichts.
- **Motion Photo (eingebettet):** Der Index-Worker liest beim Lesen der Metadaten das XMP im JPEG-Kopf (`GCamera:MicroVideo*`, `Camera:MotionPhoto` und `Item:Length` im `Container:Directory`, Samsung `MotionPhoto_Data`). Das Ergebnis ist der Versatz des Videos vom Dateiende.
  - Neue Spalte `motion_offset` mit Schema-Version 8. Bekannte Fotos werden einmal neu gelesen (`UPDATE photos SET mtime = 0`, wie bei v3).
  - Die Information kommt wie das Aufnahmedatum über `index://updated` ins Raster.
- **Abspielen:** [video.rs](../../src-tauri/src/video.rs) `serve` bedient `lk-video://…?motion=1`.
  - Bei einem Paar wird die MOV-Datei ausgeliefert.
  - Bei Motion Photos nur der Byte-Bereich ab dem Versatz, mit eigenem Range-Handling. Die Datei wird nur gelesen.
  - Raster und Einzelansicht zeigen ein kleines Symbol „LIVE“.
  - In der Einzelansicht spielt das Überfahren des Symbols die Bewegung ohne Ton ab, ebenso ein Tastendruck. Die Taste wird gegen die bestehende Belegung geprüft, Vorschlag **L**.
  - Am Ende der Bewegung kehrt die Ansicht zum Foto zurück.
- **Dateioperationen gemeinsam:** Die MOV-Datei eines Paars wird ein „Begleiter“ wie die Sidecars.
  - [trash.rs](../../src-tauri/src/trash.rs) `own_sidecars` wird zu „gehört zu diesem Foto“ erweitert, nur wenn das Foto das Bild des Paars ist.
  - Damit gehen automatisch mit: `files.rs` `with_sidecars` (Umbenennen, Verschieben, Kopieren), Papierkorb und Rückgängig.
  - Beim Umbenennen behält die MOV-Datei ihre eigene Endung.
  - Einsortieren wird nur durch Tests belegt.
- **Umbenennen bei Motion Photos:** Ein Motion Photo ist eine einzige Datei, und Lichtkasten erkennt es am Inhalt. Das `.MP` im Pixel-Namen ist nur eine Gewohnheit, manche Apps achten aber darauf. Deshalb behält Einsortieren mit Namen nach Datum die Markierung: `PXL_20261213_095620123.MP.jpg` wird zu `IMG_20261213-095620.MP.jpg`. Ob eine Datei ein Motion Photo ist, liest Einsortieren aus dem XMP-Kopf. Umbenennen von Hand übernimmt den getippten Namen.
- **Export und Herausziehen:** nur das Foto, wie Apple Fotos standardmäßig. Steht so in der README.

## #82 Drucken

- **Menü:** Datei › Drucken … (⌘P) in [menu.rs](../../src-tauri/src/menu.rs) mit `PRINT_ID`. Aktiv wie Export, für Einzelansicht, Auswahl oder Ablage, sonst ausgegraut.
- **Dialog `PrintDialog.svelte`**
  - Vier Layouts: ganzseitig, 2 pro Seite, 4 pro Seite, Kontaktbogen (4×5 mit Dateinamen).
  - Dazu „Ränder“ an/aus und Hoch- oder Querformat automatisch nach der Mehrheit der Fotos.
  - Vorschau der Seiten im Dialog, mit Blättern.
  - Reine Seitenaufteilung in `src/lib/print/layout.ts` mit Tests.
- **Druckansicht:** Ein verstecktes Element im Hauptfenster mit `@media print`-CSS. Nur dieses wird gedruckt, mit einem Foto oder Raster pro `@page`.
  - Die Bilder kommen über `lk-image` mit `&e=<edit>`: ganzseitig `s=3840`, 2 und 4 pro Seite `s=2560`, Kontaktbogen das Vorschaubild 640. Bearbeitungen sind also wie beim Export enthalten.
  - Erst wenn alle Bilder geladen sind, ruft das Frontend die Rust-Funktion `print_page` auf, also `WebviewWindow::print()` von Tauri 2. Das öffnet den Systemdruckdialog von macOS mit Drucker, Papier, Anzahl und Vorschau.
  - Keine eigenen Farb- oder Druckeroptionen.
- **Risiko:** Der Druck aus WKWebView beachtet `@page`-Ränder nicht überall. Fallback, falls der Test das zeigt: Die Seiten werden in Rust per Core Graphics als PDF gerechnet und per `NSPrintOperation` gedruckt. Das wäre eine wesentliche Abweichung, also käme ich vorher mit einem neuen Plan zurück.

## #81 Videos kürzen

- **Werkzeug:** **AVFoundation** `AVAssetExportSession` mit `AVAssetExportPresetPassthrough` und `timeRange`. Kein Neukodieren, kein ffmpeg, keine neue Abhängigkeit außer weiteren Features von `objc2-av-foundation` (MIT/Apache, schon im Projekt: `AVAssetExportSession`, `AVMediaFormat`). `check-licenses.sh` bleibt damit grün.
- **Rust** `src-tauri/src/video_trim.rs`
  - `trim_video(path, start, end, title)`: Der Speicherdialog schlägt den ersten freien Namen `stem (gekürzt).ext` neben dem Original vor. `proposed_copy`-Muster aus [edit/export.rs](../../src-tauri/src/edit/export.rs).
  - Es wird in eine versteckte temporäre Datei im Zielordner exportiert und dann mit `create_new`/`link` an den Namen gebracht. So wird nie überschrieben, auch nicht bei einem Wettlauf.
  - Danach `reindex`.
  - Container wie das Original (mov→mov, mp4/m4v→mp4).
  - Fortschritt über einen Channel, abbrechbar.
- **Begleitdaten:** Videos haben heute keine Sidecars (`entry_for`: `!kind.is_video()`). Ist doch eine `video.mov.xmp` von einem anderen Programm da, wird sie als `neuer-name.mov.xmp` mitkopiert. Sonst ist das Kriterium ohne Inhalt. So steht es auch im Ticket.
- **Frontend** [SingleView.svelte](../../src/lib/components/SingleView.svelte)
  - „Kürzen“ steht in den Video-Steuerelementen und im Menü Bild.
  - Es öffnet eine Leiste über dem Positionsregler mit zwei Griffen (Anfang, Ende), bedienbar mit Maus und Pfeiltasten.
  - Beim Ziehen springt das Video zur Stelle. „Vorschau“ spielt nur den Bereich.
  - Dazu „Als Kopie sichern“ und „Abbrechen“.
  - Nicht abspielbare Videos (`video.unplayable`): Kürzen ist ausgegraut.
  - Es gibt eine Reine-Logik-Datei `src/lib/view/trim.ts` (Griffe begrenzen, Mindestlänge 1 s, Formatierung) mit Tests.
- Passthrough schneidet am Anfang auf das nächste Schlüsselbild davor. Das wird in der README in Alltagssprache erwähnt („der Anfang kann um einen Bruchteil einer Sekunde früher liegen“).

---

## Doku (in den jeweiligen Commits)

- **README.md** (englisch): Captions, On This Day, place names (offline, GeoNames credit, privacy: computed on device, never written), Live and Motion Photos (what moves together, export = still only), Print, Trim video.
- **docs/plaene/grundlagen.md**: `dc:description` beim Sidecar-Format.
- **docs/plaene/prio-a-0.3.md**: dieser Plan plus die Bestandsaufnahme zu #86.
- **docs/entwicklung.md**: `make-places.sh`, Datenstand, Index-Schema v8, neue Module.
- **docs/sprache.md**: neue Begriffe (Bildunterschrift, Live-Foto, Kürzen, Kontaktbogen).
- **i18n**: `de.json`/`en.json` für alle Texte. Menü-Texte in `menu.rs` beide Sprachen.

## Deploy

Kein automatischer Deploy. Nach allen sechs Tickets frage ich einmal, ob ein Release 0.3.0 (`scripts/release.sh`, Notes `docs/releases/0.3.0.md`) gebaut werden soll.

## Offene Fragen

Mit dem Plan freigegeben, als Vorschlag umgesetzt, bis etwas anderes gesagt wird:

1. **#86 Taste zum Abspielen:** **L**, sofern frei.
2. **#80 Diashow:** Bildunterschriften standardmäßig **an**.
3. **#81:** Name der Kopie „(gekürzt)“ bzw. „(trimmed)“.

---

## Abnahme und Test (gesammelt)

### A. Automatische Tests (laufen vor jedem Commit)

```sh
npm run check
npm test                              # vitest
cd src-tauri && cargo test && cargo clippy --all-targets
scripts/check-licenses.sh && scripts/make-notices.sh
```

Neue Tests:

| Ticket | Rust | TypeScript |
|---|---|---|
| #80 | `xmp`: Caption lesen (x-default, erstes li, Element- und Attributform), schreiben, ändern, entfernen; Rundlauf LIGHTROOM/DARKTABLE byte-gleich außer dem Feld; andere Sprachen bleiben. `sidecar`: SetCaption legt bei leerem Text kein Sidecar an. `files`/`trash`: Caption übersteht Umbenennen, Verschieben, Kopieren. `intake`: Caption kommt mit | `filter.test.ts`: Treffer über ein Wort der Bildunterschrift, ohne Akzente; Undo-Schritt |
| #83 | – | `timeline.test.ts`: `onThisDay` mit gleichem Tag in mehreren Jahren, heutigem Jahr ausgeschlossen, ohne `taken` ausgeschlossen, 29. Februar, leeres Ergebnis |
| #85 | `places`: Lissabon (38.72, -9.14) → „Lissabon“/„Lisbon“, Portugal; Punkt auf offener See → kein Ort; Rasterzellen-Grenze und Datumsgrenze (±180°); Ladezeit der Datei < 200 ms | `filter.test.ts`: Suche „lisbon“ und „lissabon“; Karten-Gruppe nimmt den häufigsten Ort |
| #86 | `folder`: Paar HEIC+MOV wird ein Eintrag mit `motion`; MOV ohne Bild bleibt; Groß- und Kleinschreibung. `trash`/`files`: Paar geht gemeinsam in den Papierkorb, wird gemeinsam umbenannt (MOV behält Endung), verschoben und kopiert; Rückgängig bringt beide. Motion-Photo-Erkennung an kleinen synthetischen JPEGs (Google- und Samsung-Form), Versatz korrekt. `video`: Range-Anfragen im eingebetteten Bereich. Index-Migration 7→8 | Raster-Eintrag zeigt Symbol (Komponententest falls vorhanden) |
| #82 | Menüpunkt aktiv/inaktiv je Zustand | `print/layout.test.ts`: Seitenzahl je Layout, Ausrichtung nach Mehrheit, Kontaktbogen 20 pro Seite, Reihenfolge stabil |
| #81 | Namensvorschlag frei, nie belegt; Export eines kurzen Testvideos (`--ignored`, echtes AVFoundation): Länge ≈ Bereich, Original byte-gleich unverändert, vorhandener Name wird nicht überschrieben | `trim.test.ts`: Griffe begrenzen, Mindestlänge, Zeitformat |

Leistung: `scans_50000_photos_quickly` und `counts_50000_photos_quickly` (`--release --ignored`) bleiben in ihren Grenzen, trotz Paar-Erkennung im Scan.

### B. Abnahme in der App (`scripts/dev.sh`, Testordner mit Kopien, state.json vorher sichern)

Testordner: JPGs mit und ohne GPS (Lissabon, Ostseeküste), ein Foto vom heutigen Tag vor 1 und 3 Jahren, ein iPhone-Paar HEIC+MOV, eine Pixel `PXL_….MP.jpg`, ein MOV und ein MP4, ein schreibgeschützter Ordner.

**#80 Bildunterschrift**
- [ ] Info-Panel: Text eingeben, Enter. `bild.jpg.xmp` enthält `dc:description`, die Bilddatei ist unverändert (Prüfsumme davor und danach).
- [ ] Text ändern und löschen. Bei leerem Text verschwindet das Feld, ein vorher nicht vorhandenes Sidecar entsteht nicht.
- [ ] ⌘Z nimmt die Änderung zurück.
- [ ] Die Einzelansicht zeigt den Text. Die Diashow zeigt ihn, der Schalter blendet ihn aus und bleibt gemerkt.
- [ ] Die Suche nach einem Wort aus dem Text findet das Foto.
- [ ] Nach Umbenennen, Verschieben, ⌥-Ziehen in einen anderen Ordner und Einsortieren steht der Text noch da.
- [ ] In einem schreibgeschützten Ordner ist das Feld gesperrt, mit Hinweis.
- [ ] Englische Oberfläche: alle Texte übersetzt.

**#83 An diesem Tag**
- [ ] Zeitleiste: Der Abschnitt steht oben, gruppiert nach „vor 1 Jahr“ und „vor 3 Jahren“.
- [ ] Ohne passende Fotos fehlt der Abschnitt ganz.
- [ ] Einklappen bleibt nach einem Neustart erhalten.
- [ ] Ein Klick öffnet die Einzelansicht. Mit ←/→ geht es nur durch die Fotos von „An diesem Tag“.
- [ ] Nach dem Löschen des Caches baut sich der Abschnitt wieder auf.

**#85 Ortsnamen**
- [ ] Im WLAN-losen Zustand (Netz aus) zeigen die Bildinfos „Lissabon, Lissabon, Portugal“, auf Englisch „Lisbon …“.
- [ ] Die Suche „Lissabon“, „Lisbon“ und „Portugal“ findet die Fotos, auch in der Zeitleiste.
- [ ] Die Karte zeigt bei einer Gruppe den Ortsnamen.
- [ ] Keine Datei im Fotoordner ändert sich (mtime und Prüfsummen vorher und nachher).
- [ ] README nennt GeoNames und erklärt, dass alles auf dem Gerät passiert. Der Über-Dialog nennt die Quelle.

**#86 Live und Motion Photos**
- [ ] Das iPhone-Paar ist ein Eintrag mit LIVE-Symbol, der Zähler im Ordner stimmt.
- [ ] Überfahren des Symbols und die Taste spielen die Bewegung, danach kehrt die Ansicht zum Foto zurück.
- [ ] Die Pixel-Datei hat ein LIVE-Symbol, spielt ab und ist danach byte-gleich.
- [ ] Umbenennen: Beide Dateien heißen neu, mit ihren eigenen Endungen.
- [ ] Verschieben, ⌥-Kopieren und Papierkorb behandeln beide Dateien, ⌘Z holt beide zurück.
- [ ] Einsortieren: Das Paar landet mit gleichem neuen Namen im Ziel.
- [ ] Einsortieren mit Namen nach Datum: Aus `PXL_….MP.jpg` wird `IMG_….MP.jpg`, und die Datei ist byte-gleich.
- [ ] Export und Herausziehen in den Finder liefern nur das Foto.
- [ ] Ein einzelnes MOV ohne Bild erscheint weiter als Video.

**#82 Drucken**
- [ ] ⌘P in der Einzelansicht, mit Auswahl und mit der Ablage. Ohne Fotos ist der Menüpunkt ausgegraut.
- [ ] Alle vier Layouts erscheinen in der Vorschau, die Seitenzahl stimmt.
- [ ] Der Systemdruckdialog öffnet sich. „Als PDF sichern“ zeigt das richtige Layout und die Ränder, ein bearbeitetes Foto ist bearbeitet gedruckt.
- [ ] Das Original ist unverändert.
- [ ] Hell und dunkel: Der Dialog ist lesbar, der Druck immer auf Weiß.

**#81 Videos kürzen**
- [ ] MOV: Kürzen, Griffe ziehen, die Vorschau spielt nur den Bereich.
- [ ] „Als Kopie sichern“ schlägt `clip (gekürzt).mov` vor. Die neue Datei hat ungefähr die gewählte Länge und dieselbe Qualität, und sie war schnell fertig (kein Neukodieren).
- [ ] Das Original ist byte-gleich. Ein vorhandener Name wird nie überschrieben (Dialog „ersetzen“ führt zu einer Fehlermeldung, nicht zum Überschreiben).
- [ ] MP4 genauso.
- [ ] Ein nicht abspielbares Video: Kürzen ist ausgegraut.
- [ ] Abbrechen während des Exports hinterlässt keine Datei.

**Querschnitt**
- [ ] `docs/sprache.md`-Regeln eingehalten: Du-Form, Alltagswörter.
- [ ] Alle neuen Styles nur über Tokens, hell und dunkel geprüft.
- [ ] README mitgezogen. `check-licenses.sh` und `make-notices.sh` laufen ohne Fehler.
