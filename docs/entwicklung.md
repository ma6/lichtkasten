# Entwicklung

## Voraussetzungen (macOS, Apple Silicon)

- Xcode Command Line Tools: `xcode-select --install`
- Rust (stable): `brew install rust` oder über rustup
- Node.js 22 oder neuer
- Für die Lizenzen: `cargo install cargo-deny --locked` und
  `cargo install cargo-about --locked --features cli`

## Starten

```sh
npm install
scripts/dev.sh
```

`scripts/dev.sh` startet `npm run tauri dev` mit einem Konfig-Overlay, damit
Fenster, Dock und ⌘-Tab „Lichtkasten (dev)“ zeigen. So lässt sich der Dev-Build
nie mit der installierten App verwechseln, die daneben laufen darf. Das
Overlay ersetzt das `windows`-Array als Ganzes; das Skript übernimmt deshalb
das Hauptfenster aus `tauri.conf.json` bzw. `tauri.macos.conf.json` und
ändert nur den Titel. Menüpunkte („Über Lichtkasten“, „Lichtkasten beenden“) zeigen
weiter den echten Namen (`APP_NAME` in `menu.rs`).

**Dev-Build beenden:** über den Pfad, nicht über den Namen.
`pgrep -x lichtkasten` findet auch `/Applications/Lichtkasten.app`:

```sh
pgrep -f target/debug/lichtkasten   # nur der Dev-Build
ps -o lstart,comm -p <pid>     # vor dem kill prüfen
```

Hot Reload gilt für die Oberfläche; Änderungen am Rust-Code starten die App
neu.

## Prüfen

```sh
npm test                    # Unit-Tests der Oberfläche (vitest)
npm run check               # Svelte- und TypeScript-Prüfung
cd src-tauri && cargo test  # Rust-Tests
cargo clippy --all-targets  # Rust-Lints (in src-tauri)
scripts/check-licenses.sh   # alle Abhängigkeiten MIT-kompatibel?
```

Tests prüfen auch die Texte: gleiche Schlüssel in `de.json` und `en.json`,
keine Ausrufezeichen, keine Großbuchstaben als Gestaltung, Auslassungspunkte
nach [sprache.md](sprache.md).

Von Hand prüfen, was Tests nicht sehen: hell und dunkel, Deutsch und
Englisch, Tastatur (Tab, Fokusring), VoiceOver für neue Statusmeldungen.

### Messung für große Ordner (#87)

Nicht Teil von `npm test` und `cargo test`. Ziele: erster Inhalt unter
0,5 s, Suche pro Tastendruck unter 50 ms, Zeitleiste über 50.000 Fotos
unter 1 s.

Testsammlung erzeugen (echte JPEGs mit Datum und Ort, als APFS-Klone, die
kaum Platz kosten; nie einchecken):

```sh
scripts/make-big-folder.sh /tmp/gross 50000          # alle in einem Ordner
scripts/make-big-folder.sh /tmp/baum 50000 100       # 100 Unterordner 2015/01 …
```

Rust (Release-Build):

```sh
cd src-tauri
cargo test --release -- --ignored scans_50000_photos_quickly --nocapture   # Ordner lesen
cargo test --release -- --ignored counts_50000_photos_quickly --nocapture  # Ordner zählen
cargo test --release -- --ignored makes_100_thumbnails_quickly --nocapture # Vorschaubilder
LK_TIMELINE=/tmp/gross cargo test --release --lib timeline_timing -- --ignored --nocapture
cargo test -- --ignored real_trash_round_trip   # echter Papierkorb, legt zurück
```

`timeline_timing` füllt einen Index auf der Platte kalt und warm und misst
danach Abfrage und Einträge der Zeitleiste.

Was die Inhaltserkennung (#84) in echten Fotos sieht und wie schnell (etwa
25 Fotos pro Sekunde auf Apple Silicon):

```sh
LK_LABELS=<ordner> cargo test --release --lib labels_timing -- --ignored --nocapture
```

Oberfläche, mit 50.000 Einträgen: Sortieren, Suche, Layout und was ein
Schwung Aufnahmedaten aus dem Index auslöst. `vitest.perf.config.js` nimmt
Svelte wie in der App (Browser-Runtime), sonst wären `$state`-Proxys nicht
dabei:

```sh
LK_PERF=1 npx vitest run --config vitest.perf.config.js src/lib/perf.test.ts
```

In der App: Der Debug-Build schreibt „erstes Vorschaubild nach … ms“ ins
Terminal. Speicher mit `footprint <pid>` für `target/debug/lichtkasten` und
den zugehörigen Prozess `com.apple.WebKit.WebContent` (WebKit Malloc ist der
JavaScript-Speicher). Die Fenster müssen sichtbar sein: Im Hintergrund oder
bei Bildschirmschoner drosselt WebKit Zeitgeber und Zeichnen.

```sh
scripts/dev.sh -- -- /tmp/gross
```

Was dabei gilt: Große Listen (`folder.entries`, Kartenpunkte) sind
`$state.raw` und werden nur ersetzt, nie verändert; ein tiefer Proxy kostete
bei 50.000 Fotos pro Index-Schwung 0,2 s und hunderte MB.

## Build

`.dmg`, Signatur, Lizenzhinweise, Updates und Release: siehe
[build.md](build.md).

## Aufbau

```text
src/                     Oberfläche (SvelteKit, nur Client, kein SSR)
  app.html               lädt theme-init.js vor dem ersten Zeichnen
  routes/+layout.svelte  lädt Styles, Einstellungen, Theme, Sprache, Menüsprache
  routes/+page.svelte    Hauptfenster: Seitenleiste (Vibrancy), Startbildschirm, geöffneter Ordner
  lib/folder/            geöffneter Ordner (folder) und Ordnerbaum (tree): Zustand, Einlesen, Tastatur
  lib/grid/              Geometrie des Rasters: Spalten, sichtbare Zeilen, Scrollziel, Tasten
  lib/search/            Suche nach Inhalt (#84): deutsche Namen der Vision-Begriffe (labels-de.txt), Treffer (labels.ts)
  routes/settings/       Einstellungsfenster (eigenes natives Fenster)
  routes/about/          „Über Lichtkasten“: Icon, Version, Links, Lizenz, Drittlizenzen
  lib/links.ts           Adressen außerhalb der App (GitHub, Website, Releases)
  lib/update/            Updates: suchen, laden, neu starten
  lib/i18n/              Texte de/en, t()
  lib/format.ts          Zahlen, Prozente, Größen je Sprache
  lib/announcer.svelte.ts Ansagen für Screenreader (Live-Region im Layout)
  lib/settings.svelte.ts Einstellungen (tauri-plugin-store, fensterübergreifend)
  lib/theme.ts           hell/dunkel nach dem System oder nach Wahl
  lib/platform.ts        Plattform-Erkennung und Verhaltensunterschiede
  lib/styles/            tokens.css, base.css, settings.css, platform/<os>.css
  lib/components/        Svelte-Komponenten (FolderTree: Ordnerbaum, PhotoGrid: Raster mit Vorschaubildern)
static/theme-init.js     setzt Theme, Plattform und Sprache vor dem ersten Zeichnen
src-tauri/               Rust-Kern
  src/lib.rs             Fenster, Plugins, Befehle
  src/menu.rs            natives Menü, übersetzt (mit „Ordner öffnen …“, „Zuletzt geöffnet“)
  src/update.rs          Updates, die sich beim Beenden selbst installieren
  src/folder.rs          Ordner einlesen, Unterordner und Zählung für den Baum, Schreibrecht prüfen (öffnet nie eine Datei)
  src/recent.rs          zuletzt geöffnete Ordner (Pfade in state.json)
  src/saved.rs           gemerkte Ordner (Pfade in state.json, eigene Reihenfolge)
  src/photo_folders.rs   Fotoordner: Grundlage von Zeitleiste, Karte, Personen (Pfade in state.json, sonst Bilder)
  src/albums.rs          Alben (Liste aus dem Index, neue in state.json)
  src/collections.rs     Sammlungen aus vielen Ordnern: Zeitleiste, Fotos eines Orts oder einer Person
  src/faces/             Personen: Gesichter finden (macos.rs), Cache im Index (store.rs), Gruppen und Namen (people.rs), Ausgeblendete (hidden.rs, state.json)
  src/labels/            Suche nach Inhalt (#84): Vision-Begriffe (macos.rs), Cache im Index (store.rs), Hintergrund-Worker (mod.rs)
  src/tray.rs            Ablage (Pfade in state.json)
  src/files.rs           Umbenennen und Verschieben mit Begleitdateien
  src/intake/            Einsortieren: Ziel und Namen (plan.rs, rein), Aufnahmedatum (date.rs), Kopieren und Prüfen (run.rs), Einstellungen, Worker, Befehle (mod.rs), überwachte Ordner (watch.rs)
  src/background/        Einsortieren ohne Fenster (#119): wann die App weiterläuft (mod.rs), Symbol und Menü in der Menüleiste (menubar.rs), Start mit dem Mac (login.rs), Mitteilungen (notify.rs), Frage bei ⌘Q (quit.rs), stiller Neustart für ein Update (update.rs), letztes Ergebnis und offene Probleme (journal.rs, rein)
  src/folderfile.rs      Ordnerdatei .lichtkasten (Einstellungen des Ordners, z. B. Reihenfolge)
  src/watch.rs           Ordner überwachen (FSEvents über notify, gebündelt)
  src/index.rs           Index im Cache (SQLite): Aufnahmedaten, Tags, Alben über Ordner hinweg
  src/xmp.rs, sidecar.rs Begleitdateien lesen und schreiben (Sterne, Tags, Alben, Bearbeitung)
  src/thumbs/            Vorschaubilder: ImageBackend (macos.rs: ImageIO, AVFoundation), Cache, Warteschlange, lk-thumb, lk-image
  src/edit/              Bearbeiten: Rezept (mod.rs), Rendern mit Core Image (macos.rs), Vorschau, Drehen, neue Dateien (export.rs)
  src/video.rs           Videos über lk-video mit HTTP-Range
  src/video_trim.rs      Videos kürzen: AVAssetExportSession ohne Neukodieren, Kopie daneben
  src/awake.rs           Bildschirm wach halten während der Diashow
  src/cleanup/           Aufräumen: Messen (measure.rs, rein), Vision (macos.rs), Gruppen, Vorschlag, Befehle (mod.rs)
  Info.plist, InfoPlist/ Texte der Rückfragen von macOS zum Dateizugriff, de/en
  tauri.conf.json        gemeinsame Konfiguration
  tauri.macos.conf.json  macOS: Overlay-Titelleiste, Transparenz für Vibrancy
  Entitlements.plist     Hardened Runtime, Ausnahmen
  capabilities/          Rechte der Fenster
  deny.toml, about.toml  Lizenz-Allowlist (cargo-deny, cargo-about)
scripts/                 dev.sh, release.sh, Lizenzen, Icons, Cask
packaging/homebrew/      Vorlage des Homebrew-Casks
```

**Fenster:** Das Hauptfenster steht in `tauri.conf.json` mit `"create":
false` und wird in `setup` über `create_main_window` gebaut, damit Rust die
Vibrancy (`NSVisualEffectMaterial::Sidebar`) anlegen kann. Einstellungen und
„Über“ öffnet Rust (`open_settings`, `open_about`); den übersetzten Titel
gibt die Oberfläche mit. Auf dem Mac steht er nicht in der Titelleiste
(`hidden_title`), nur im Menü „Fenster“ und für VoiceOver. Kommt der Befehl
aus dem nativen Menü, schickt Rust `menu://open-settings` bzw.
`menu://open-about` ans Hauptfenster, das dann mit Titel öffnet. Neue
Fenster brauchen ihr Label in `capabilities/default.json`.

**Ohne Fenster weiterlaufen (#119, macOS):** Schließt das letzte Fenster und
ist `background::active`, hält `lib.rs` das `ExitRequested` ohne Code auf und
nimmt die App aus dem Dock (`ActivationPolicy::Accessory`). Beenden (Dock, Menü
am Symbol) und der Neustart nach einem Update tragen einen Code oder kommen
gar nicht erst als `ExitRequested`; sie werden nie aufgehalten. Jede Stelle,
die ein Fenster baut, ruft vorher `background::window_opens`, sonst fehlt das
Dock-Symbol. `RunEvent::Reopen` (Spotlight, Dock, Finder, `open`) holt das
Hauptfenster. Ohne Hauptfenster ist `background::resting()` wahr: Gesichter,
Inhalte und das Lesen geänderter Ordner ruhen, `main_opened` holt es nach.
Den stillen Start erkennt `login::launched_at_login` am Startereignis von
macOS (`oapp` mit `lgit`), lesbar nur während `setup`. Anmeldeobjekte und
Mitteilungen kennt macOS nur für ein App-Bundle (`login::bundled`); zum Testen
`npm run tauri build -- --debug --bundles app` mit eigener Kennung bauen.
Threads, die im Leerlauf weiterlaufen, müssen blockierend warten, nicht in
kurzen Abständen nachsehen. `awake::Working` hält macOS davon ab, einen
Durchgang ohne Fenster zu drosseln. Das Symbol (`icons/menubar.png`) erzeugt
`scripts/make-icons.sh`.

**Update ohne Fenster (#126, macOS):** Wartet ein geladenes Update aufs
Beenden und die App läuft ohne Fenster weiter, startet
`background/update.rs` sie 10 s nach dem letzten Fenster neu, sobald kein
Einsortieren läuft; installiert wird dabei wie immer bei `RunEvent::Exit`. Die
Datei `restart-quietly` im Datenordner sagt dem neuen Start, dass er kein
Fenster öffnet. Sie gilt einmal und höchstens 60 s. Gesucht und geladen wird
nur mit Hauptfenster.

**⌘Q (#125, macOS):** „Lichtkasten beenden“ ist ein eigener Menüeintrag
(`menu::QUIT_ID`), der vorgefertigte ruft `terminate:` ohne Umweg.
`background/quit.rs` fragt mit `NSAlert`, gestartet über
`NSRunLoop.performBlock`, nicht aus dem Menüereignis heraus. „Ganz beenden“
hat dort ⌘Q als Kürzel. Mit „immer“ bleibt die App nach dem Schließen noch
1,2 s vorn (`linger`), damit ein zweites ⌘Q hier ankommt und nicht im
Programm dahinter. Wiederholungen einer gehaltenen Taste zählen nicht.

**Ordner öffnen:** Jeder Weg (Menü ⌘O, Button, „Zuletzt geöffnet“, später
Drag-and-drop und „Öffnen mit“) endet in `open_folder` in `lib.rs`. Die
Funktion trägt den Pfad in „Zuletzt geöffnet“ ein, baut das Menü neu, legt
den Pfad in `pending_open` und schickt `folder://pending` ans Hauptfenster;
ist es geschlossen, entsteht es neu. Die Oberfläche holt den Pfad mit
`take_pending_open` ab (auch gleich nach dem Laden, damit nichts verloren
geht) und liest den Ordner mit `scan_folder`: Rust schickt `started`,
Pakete zu 500 Einträgen, `finished` oder `failed` über einen `Channel`.

**Von außen öffnen:** `Info.plist` meldet Ordner, Bilder und Videos als
Dokumenttypen (`LSHandlerRank` `Alternate`, nie Standardprogramm). Finder
(„Öffnen mit“, Dock-Symbol), `open` und der Befehl `lichtkasten`
(`src-tauri/bin/lichtkasten`, im Bundle unter `Contents/Resources/bin`,
vom Cask als `binary` verlinkt) kommen als `RunEvent::Opened` an, Pfade auf
der Kommandozeile des Dev-Builds über `std::env::args`. Alle gehen durch
`resolve_open` (Ordner als Ordner, Bild oder Video als sein Ordner mit
Auswahl) und dann `open_folder`. Der Befehl ruft `open -b`, deshalb gibt es
nie zwei Lichtkasten und keine Single-Instance-Bibliothek. Startet die App
durch ein `Opened`, kommt das Ereignis vor `setup`: `AppState` wird deshalb
am Builder registriert, und `early_open` sammelt die Pfade, bis `setup` sie
öffnet. Finder schickt Ordner mit `/` am Ende; `open_folder` entfernt es.
Bei Ordnern zeigt der Finder kein „Öffnen mit“; dafür bietet Lichtkasten
den Dienst „In Lichtkasten öffnen“ (`NSServices` in `Info.plist`, nur
`public.folder`, übersetzt in `InfoPlist/<lang>.lproj/ServicesMenu.strings`).
`services.rs` meldet in `setup` einen Provider mit `openFolder:userData:error:`
an; die Pfade gehen wie `Opened` durch `receive_paths`, also auch beim
Kaltstart über `early_open`. Testen ohne Finder: Bundle mit `lsregister -f`
registrieren, `pbs -update`, dann `NSPerformService("In Lichtkasten öffnen", …)`. Zum Testen im
Dev-Build: `scripts/dev.sh -- <pfad>`.

**Seitenleiste und Ordnerbaum:** Zwei Bäume (`FolderTree`, je ein ARIA-Baum
mit mehreren Wurzeln): „Gemerkte Ordner“ (`saved.rs`, Pfade unter
`savedFolders` in `state.json`, deine Reihenfolge) und „Zuletzt geöffnet“
(`recent.rs`) ohne die gemerkten. `loadSidebar` holt beide Listen, bei
`saved://changed` und `recent://changed` neu. Ein von außen geöffneter Ordner
wird aufgeklappt und frisch gelesen (`openRoot`); ein Klick im Baum ruft
nur `openFolder` und ändert „Zuletzt geöffnet“ nicht. Fehlt ein gemerkter
Ordner (Platte nicht da), steht er ausgegraut ohne Unterordner in der Liste.
Ein fehlender unter „Zuletzt geöffnet“ ist ausgeblendet (`tree.recentShown`),
bis er wieder da ist; geprüft wird auch, wenn das Fenster nach vorn kommt.
Der Papierkorb kommt nie in die Liste (`in_trash` in `recent.rs`, #109).
Kontextmenü (Rechtsklick, ⇧F10) über `Menu.popup` aus `@tauri-apps/api/menu`;
„Im Finder zeigen“ geht über den Befehl `reveal_folder`, damit der Opener im
WebView auf Web-Links beschränkt bleibt. Gemerkte Wurzeln lassen sich ziehen:
Pointer-Events am Fenster, weil Tauris Datei-Drop HTML-Drag-and-drop
abfängt; `reorder_saved` nimmt nur eine Reihenfolge derselben Pfade an.
„Datei › Ordner merken“ meldet sein Etikett über `MenuState.folderSaved`.

**Ordner überwachen:** `watch.rs` mit `notify` (FSEvents). Beobachtet werden
die Fotoordner und die gemerkten Ordner rekursiv (ohne verschachtelte
doppelt, `photo_folders::outermost`) und der gezeigte Ordner allein, wenn er
nicht in einem davon liegt (`wanted`, getestet); `watch_folder` meldet den
gezeigten Ordner und gibt seinen echten Pfad zurück (`/tmp` heißt bei
FSEvents `/private/tmp`). `Bundler` sammelt die Ordner der Ereignisse, bis
300 ms Ruhe ist, höchstens 1 s, und schickt sie als ein `fs://changed`;
versteckte Dateien (`.DS_Store`, eigene Temporärdateien) zählen nicht. Das
Frontend liest den gezeigten Ordner still neu (`refreshFolder`, höchstens
einmal zugleich, `mergeEntries` behält unveränderte Einträge) und die
betroffenen Ordner im Baum (`refreshTree`). Geänderte Fotos haben eine neue
mtime und damit neue URLs für Vorschaubild und große Ansicht. Fehlt ein
Ordner, wird er übersprungen und beim nächsten `refresh` wieder versucht. Unterordner liest `list_subfolders` erst
beim Aufklappen; Zahlen und ob es Unterordner gibt, liefert `folder_stats`
für alle sichtbaren Ordner in einem Aufruf (nur Namen und Eintragstyp, kein
`stat`). Versteckte Ordner, Pakete (`is_listed_folder`) und Verknüpfungen
auf Ordner zeigt der Baum nicht. Die Logik für Anzeige und Tasten
(`visibleNodes`, `keyAction`) ist rein und getestet.

**Vorschaubilder und Raster:** `PhotoGrid` rendert nur die sichtbaren Zeilen
plus zwei (`lib/grid/layout.ts`). Jede Zelle lädt
`lk-thumb://localhost/<Pfad>?s=320|640&m=<mtime>` (`convertFileSrc`); die
Zellen zeigen quadratische Ausschnitte (`object-fit: cover`); die
Größenstufe folgt aus Zellgröße × `devicePixelRatio` und der kurzen Kante, `m` sorgt für eine neue
URL, wenn sich das Foto ändert. In Rust (`src/thumbs/`) beantwortet das
Schema einen Treffer im Cache sofort, sonst kommt der Auftrag in die
Warteschlange (`queue.rs`): Worker je Kern (2 bis 8), zuerst was das Raster
per `thumbs_visible` als sichtbar meldet, sonst der neueste Auftrag.
Weggescrollte Aufträge bekommen eine Sichtliste später 410; das Raster
schickt die Liste beim Scrollen höchstens alle 100 ms und 400 ms nach dem
Stillstand noch einmal. Erzeugt werden die Bilder hinter `ImageBackend`
(`macos.rs`): ImageIO mit eingebetteter Vorschau, wenn sie scharf genug ist,
und EXIF-Drehung; Videos über AVFoundation um Sekunde 1. Der Cache liegt unter
`~/Library/Caches/<identifier>/thumbs/`, Dateiname aus FNV-1a über Pfad,
Stufe, mtime und Größe, geschrieben per Umbenennen. Löschen ist jederzeit
gefahrlos, auch bei laufender App. Die CSP erlaubt dafür nur `img-src lk-thumb: lk-image:`
(und `blob:` für die Vorschau der Bearbeiten-Ansicht), dazu `media-src lk-video:`:
Videos (#15) streamt `video.rs` über `lk-video://localhost/<Pfad>` in Stücken
nach HTTP-Range (206, offene Bereiche höchstens 4 MB), nur für Dateien, die
`kind_of` als Video kennt.
Ein schneller Ordner erscheint erst sortiert und vollständig, ein langsamer
nach 300 ms mit dem, was schon gelesen ist.

**Papierkorb:** „In den Papierkorb legen“ (⌘⌫, Menü „Datei“) schickt
`menu://trash` ans Hauptfenster; `trashSelected` ruft `trash_photos` mit
allen ausgewählten Fotos (`src/trash.rs`); sie sind zusammen ein Schritt. Das geht nur über `NSFileManager trashItemAtURL`, nie
endgültig; ohne Papierkorb (manche Netzlaufwerke) gibt es `noTrash`. Das
Sidecar `name.xmp` wandert mit, `stem.xmp` nur, wenn kein anderes Foto den
Stamm teilt (`own_sidecars`). Jeder Befehl ist ein Schritt auf einem
Rückgängig-Stapel im Speicher (50 Schritte). „Widerrufen“ ist ein eigener
Menüeintrag (`menu://undo` ans Fenster vorn): In einem Textfeld macht er
`execCommand("undo")`, sonst `undo_trash`, das erst alles prüft und dann
per `rename` zurücklegt, nie überschreibt. Den Menüeintrag schaltet das
Hauptfenster mit `set_photo_menu` an und aus, ohne das Menü neu zu bauen.

**Auswahl:** `src/lib/grid/selection.ts` rechnet sie als reine Funktionen
aus (Klick, ⌘-Klick, ⇧-Klick, ⇧-Pfeile, alle, nach dem Löschen) und ist
getestet. `selected` ist das aktuelle Foto (Tastaturfokus,
`aria-activedescendant`), `chosen` die Menge aller ausgewählten, `anchor`
der Startpunkt für ⇧-Bereiche. „Alles auswählen“ (⌘A) ist wie „Widerrufen“
ein eigener Menüeintrag (`menu://select-all` ans Fenster vorn): In einem
Textfeld markiert er den Text, sonst alle Fotos.

**Einzelansicht:** `SingleView.svelte` steht an Stelle des Rasters und zeigt
`folder.selected`; Blättern setzt die Auswahl auf das neue Foto, deshalb
ist es nach „Zurück“ im Raster ausgewählt. Die Fotos kommen über
`lk-image://localhost/<Pfad>?s=1280|2560|3840|5120|full&m=<mtime>`
(`thumbs/mod.rs`): JPEG, PNG, GIF und WebP unverändert von der Platte,
alles andere (HEIC, TIFF, RAW) als JPEG von `ImageBackend::rendition`, aus
dem ganzen Bild, nie aus der eingebetteten Vorschau, und im Cache wie die
Vorschaubilder. Diese Aufträge laufen nicht über die Warteschlange.
`s=full` lädt die Ansicht erst, wenn beim Zoomen mehr Pixel gezeigt werden,
als die Bildschirmgröße hat. Eingepasst hat das Foto runde Ecken
(`--radius-photo`), hineingezoomt nicht; Videos bekommen dafür per
`containSize` die Größe ihres Bildes statt der Bühne. Die Maße fürs Zoomen liefert `photo_size` aus
dem Dateikopf, richtig herum gedreht. Zoomstufen, Einpassen und Verschieben
rechnet `src/lib/view/zoom.ts` (getestet); 100 % heißt ein Bildpixel auf
einem Bildschirmpixel. Das Menü „Darstellung“ schickt `menu://zoom` mit
`in`, `out`, `actual` oder `fit`; im Raster ändern `in` und `out` die Größe
der Vorschaubilder. ⌘+ ist im Menü ⌘=, weil muda kein „+“ kennt; die Ansicht
nimmt ⌘+ zusätzlich selbst an. Zum Testen öffnet ein Debug-Build mit
`--view` das Foto auf der Kommandozeile gleich in der Einzelansicht:
`scripts/dev.sh -- -- --view ~/Pictures/IMG_0001.jpg`.

**Informationen (⌘I):** `PhotoInfo.svelte` neben der Bühne der
Einzelansicht und neben dem Raster (`.grid-body`), dort für `folder.selected`;
ohne Auswahl ein Hinweis, bei mehreren die Zahl. Gefragt wird 120 ms nach
dem letzten Wechsel. `photo_info` liest mit `CGImageSourceCopyPropertiesAtIndex`
nur den Dateikopf (`{TIFF}`, `{Exif}`, `{ExifAux}`, `{GPS}`); jedes Feld ist
optional, Fehlendes wird weggelassen. Das Aufnahmedatum kommt als
Ortszeit der Kamera (`2023-08-12T14:32:10`) und wird nie umgerechnet
(`formatDateTime`). Ob die Leiste offen ist, steht in der Einstellung
`showInfo`. Das Menü bekommt seinen Zustand über `set_photo_menu` als
`MenuState` (Papierkorb an/aus, „Informationen einblenden/ausblenden“).
Der KI-Hinweis (`ai.rs`, #39) kommt im selben Aufruf: eine Bytesuche (memchr)
nach der IPTC-URL `digitalsourcetype/trainedAlgorithmicMedia` bzw.
`compositeWithTrainedAlgorithmicMedia`, die in XMP und als CBOR-Text in
C2PA-Manifesten gleich aussieht, und nach den PNG-Textchunks von Stable
Diffusion (`parameters`) und ComfyUI (`prompt`, `workflow`). Das Programm
kommt aus `claim_generator_info`/`claim_generator`, sonst aus
`photoshop:Credit` oder `xmp:CreatorTool`. Gelesen wird in Blöcken von 1 MB,
höchstens 64 MB (ohne Treffer etwa 40 ms), danach die Begleitdateien.
Signaturen werden nicht geprüft.

**Begleitdateien:** `xmp.rs` liest und ändert eine kleine Feldliste (`Prop`)
mit quick-xml, ohne Dateizugriff: `xmp:Rating` (Sterne), `dc:subject` als
`rdf:Bag` (Tags), `lichtkasten:albums` als Bag aus „ID Name“ (Alben) und
`lichtkasten:edit` (Bearbeitungsrezept als JSON). Der Namensraum
`lichtkasten` ist `https://github.com/ma6/lichtkasten/ns/1.0/`. Einfache
Werte stehen als Attribut oder Element; geändert werden nur ihre Bytes. Eine
Bag wird als ganzes Element ersetzt, mit dem Präfix und der Einrückung der
Datei. Alles andere bleibt Byte für Byte, auch xpacket und Kommentare;
fehlt ein Feld, kommt es an die erste `rdf:Description` direkt unter
`rdf:RDF`, mit `xmlns`-Erklärung, wo nötig (`read`, `with`).
`sidecar.rs` nimmt Änderungen als `Change` an (`update_sidecars`: `rating`,
`addTag`, `removeTag`, `setTags`, `addAlbum`, `removeAlbum`, `renameAlbum`,
`setAlbums`, `edit`) und schreibt `name.xmp` atomar (`.name.lk-<pid>.tmp`,
dann umbenennen), nur wenn sich die Bytes ändern, nie für einen leeren Wert
ohne vorhandene Datei. Tags gelten ohne Groß- und Kleinschreibung als
gleich. Gibt es nur ein fremdes `stem.xmp`, ist dessen Inhalt der
Ausgangspunkt. `-1` (Lightroom: abgelehnt) zählt als 0 und bleibt stehen.
`scan_folder` liest Begleitdateien nur, wo eine liegt, und gibt Sterne,
Tags, Album-IDs und den Rezept-Hash (`edit`) im `Entry` mit; `sidecar_fields` liest sie
neu. Im Frontend teilen sich Sterne und Papierkorb eine Rückgängig-Liste
(`folder.svelte.ts`, 50 Schritte); Fehlgeschlagenes steht in
`folder.pending`, bis „Erneut versuchen“ oder „Verwerfen“ (liest den Wert
neu aus der Datei).

**Bearbeiten (#20–#23):** Das Rezept (`edit/mod.rs`, `Recipe`) steht als
JSON in `lichtkasten:edit`; Standardwerte fehlen darin (`{"v":1,"rotate":90}`).
`Recipe::parse` liest nur Version 1 und klemmt jeden Wert in seinen Bereich,
ein Rezept ohne Wirkung zählt als unbearbeitet. Geometrie in drei Rahmen:
rote Augen relativ zum aufrechten Original, Gerade richten um die Mitte nach
den Vierteldrehungen mit Zoom ohne leere Ecken (`cover_scale`), Zuschneiden
relativ zu diesem Rahmen. `src/lib/edit/recipe.ts` spiegelt die Rechnung für
Zuschneide- und Rote-Augen-Werkzeug (Tests auf beiden Seiten). Gerendert wird
nur in Rust (`edit/macos.rs`): ImageIO dekodiert aufrecht in der nötigen
Größe, Core Image wendet Filter und Geometrie an (ein gemeinsamer
`CIContext`), ImageIO schreibt JPEG. Ein bearbeitetes Foto trägt `e=<Hash>`
in den URLs von lk-thumb und lk-image; Rust liest das Rezept dann aus der
Begleitdatei (nicht aus der URL), umgeht die Auslieferung unverändert und
mischt den Hash in den Cache-Schlüssel (ohne Rezept bleibt der Schlüssel wie
vorher). Die Bearbeiten-Ansicht (`EditView.svelte`) holt ihre Vorschau über
`edit_preview` als Bytes (Blob-URL); Rust hält das dekodierte Foto der
Sitzung, so kostet ein Regler nur die Filter. Es läuft höchstens eine
Anfrage, der neueste Stand folgt. Geschrieben wird erst bei „Fertig“
(`save_edit`), im Raster drehen ⌘R/⌥⌘R direkt (`rotate_photos`, der
Ausschnitt dreht mit). ⌘Z/⇧⌘Z gehen in der Ansicht an ihre eigenen Schritte
(`Steps`), außerhalb ist eine Bearbeitung ein Schritt der gemeinsamen Liste.
`photo_size` rechnet das Rezept ein, damit die Zoomstufen stimmen.
Neue Dateien (`edit/export.rs`, #24/#25) rendert `macos::rendered` in voller
Größe, `macos::encode` schreibt sie mit den Metadaten des Originals
(Ausrichtung auf 1, Pixelmaße aus `{Exif}` entfernt, `{GPS}` auf Wunsch weg).
Angelegt wird nur mit `create_new`: ein belegter Name bekommt eine Zahl,
überschrieben wird nie.

**Diashow (#26):** `Slideshow.svelte` liegt als festes Overlay über dem
Fenster und schaltet es mit `setFullscreen` in den Vollbildmodus (zurück nur,
wenn es vorher keiner war). Bilder kommen über lk-image in Bildschirmgröße
mit `e=`, Videos über lk-video und laufen bis `ended`. Überblendet wird mit
CSS (`--duration-slide`, bei reduzierter Bewegung 0). `awake.rs` hält
währenddessen eine `NSProcessInfo`-Aktivität (`IdleDisplaySleepDisabled`).
Die Farben `--slideshow` und `--slideshow-text` sind in beiden Schemata dunkel.

**Aufräumen (#42, #43):** `cleanup/macos.rs` decodiert jedes Foto mit
`thumbs::macos::photo` auf 512 px, zeichnet es in Graustufen (transparente
Teile weiß) und lässt Vision laufen: `VNGenerateImageFeaturePrintRequest`
(Merkmalsvektor, auf Länge 1 gebracht, damit alle Revisionen vergleichbar
sind), `VNDetectFaceCaptureQualityRequest` und ab macOS 15
`VNCalculateImageAestheticsScoresRequest` (Klasse wird zur Laufzeit
geprüft; `isUtility` nimmt Dokumente und Bildschirmfotos aus). Die reinen
Teile stehen in `measure.rs`: Schärfe = Varianz des Laplace-Filters in der
schärfsten von 4 × 4 Kacheln, Belichtung = Mittelwert und Anteil fast
schwarzer/weißer Pixel, Gruppen nach Zeit (≤ 60 s zum vorigen) und
Abstand der Merkmale (< 0,65, bei ≤ 10 s < 0,74), Vorschlag aus Sternen,
dann Schärfe, Belichtung, Gesichtern und Ästhetik. Die Schwellen sind an
echten Handyfotos kalibriert (`LK_MEASURE=<ordner> cargo test print_measures
-- --ignored --nocapture` zeigt die Werte eines Ordners). Ergebnisse liegen
in der Tabelle `analysis` des Index (Schema 2), gültig für Größe,
Änderungszeit und `cleanup::VERSION`. `analyze_photos` misst mit bis zu
vier Threads und meldet Fortschritt über einen Channel, `cleanup_plan`
rechnet Gruppen und Misslungene aus dem Cache. `CleanupView.svelte` wählt
vor (nie Fotos mit Sternen, Tags, Album oder Bearbeitung) und legt erst auf
Knopfdruck über `trashNames` in den Papierkorb, als ein Schritt für ⌘Z.

**Sortieren und Suchen (#13, #17):** `folder.entries` bleibt nach Namen
sortiert; was das Raster zeigt, ist `visible()` in `folder.svelte.ts`, ein
`$derived` aus `sortEntries` (`sort.ts`) und `filterEntries` (`filter.ts`),
beide rein und getestet. Raster, Einzelansicht, ⌘A, die Auswahl nach dem
Papierkorb und das Neueinlesen arbeiten auf dieser Liste. Ohne Aufnahmedatum
zählt die mtime in Ortszeit, damit beides als Text vergleichbar ist;
unbekannte Daten stehen immer am Ende. Die Suche faltet Groß- und
Kleinschreibung und Akzente (`fold`), jedes Wort muss im Namen, in einem Tag
oder als Datumspräfix passen. `setQuery` behält von der Auswahl nur, was
sichtbar bleibt. Die Reihenfolge steht in der Ordnerdatei `.lichtkasten`
(`folderfile.rs`: `folder_settings`, `set_folder_setting` mit erlaubten
Schlüsseln, unbekannte bleiben erhalten, keine Datei für die
Voreinstellung); in schreibgeschützten Ordnern hält sie `sessionSorts`. Das
Menü „Darstellung › Sortieren nach“ hat Häkchen (`CheckMenuItem`), die Rust
nach jedem Klick auf den gemeldeten Stand zurücksetzt (`check_sort`), weil
macOS sie sonst selbst umschaltet; der Klick geht als `menu://sort` mit
`name`, `taken`, `size`, `asc` oder `desc` ans Fenster. ⌘F schickt
`menu://find`.

**Umbenennen und Verschieben (#27):** `files.rs` mit `rename_photo`
(`folder`, `name`, `newName`; gleiche Endung, kein Punkt am Anfang, kein
`/` oder `:`) und `move_photos` (volle Pfade, Zielordner). Beide nehmen die
eigenen Begleitdateien mit (`own_sidecars` aus `trash.rs`: `name.xmp`
immer, `stem.xmp` nur, wenn kein anderes Foto den Stamm teilt), prüfen
erst alle Ziele und überschreiben nie (`occupied`). Auf eine andere Platte
wird kopiert, die mtime übernommen und erst dann gelöscht. Die
Rückgängig-Schritte `rename` und `move` liegen im Frontend
(`folder.svelte.ts`) und benennen bzw. verschieben zurück, gruppiert nach
altem Ordner. Den Zielordner wählt `choose_target_folder` (Dialog aus
Rust, damit die Capability ohne `dialog:allow-open` auskommt). Ziehen auf
die Seitenleiste läuft über Pointer-Events in `PhotoGrid` (HTML5-Drag fängt
Tauri für Dateien von außen ab): ab 6 px Bewegung ein Schild am Zeiger,
Ziel ist das Element mit `data-drop-folder` unter dem Zeiger
(`FolderTree`), markiert mit `.drop-target`. Das Namensfeld ist ein
`<input>` in der Zelle (`renaming`), Return übernimmt, Esc bricht ab,
Wegklicken übernimmt wie im Finder.

**Alben (#19):** `albums.rs`. Die Mitgliedschaft steht im Sidecar
(`lichtkasten:albums`, „ID Name“); `albums` führt die Alben des Index mit
den hier angelegten, noch leeren aus `state.json` (`albums`) zusammen.
`create_album` vergibt eine UUID (v4). `change_album` nimmt volle Pfade und
ändert die Sidecars ordnerweise (`change_at`, danach `sidecars_changed`);
`rename_album` und `dissolve_album` gehen über alle Mitglieder laut Index.
Im Frontend ist ein Album ein Ordner mit `path` „/“ und Namen relativ dazu
(`openAlbum`, `album_entries`), mit Überschriften wie bei Unterordnern; so
gelten Sterne, Tags, Papierkorb, Umbenennen und Verschieben unverändert.
Die Sortierung gilt dort nur für die Sitzung, und weder Überwachung noch
`.lichtkasten` gelten für „/“. Umbenennen und Verschieben lassen den Index
die betroffenen Ordner neu lesen; `index://albums` lädt die Liste neu.

**Ablage (#18):** `tray.rs` hält die Pfade unter `tray` in `state.json`
(`tray_items`, `set_tray`, beide sagen je Pfad, ob die Datei noch da ist).
`tray.svelte.ts` zeigt Änderungen sofort und speichert dann. `Tray.svelte`
steht unten in `main`, sobald die Ablage etwas enthält; sie ist Ziel beim
Ziehen aus dem Raster (`data-drop-tray`). Taste A in Raster und
Einzelansicht legt die Auswahl hinein. Umbenennen und Verschieben in
Lichtkasten ziehen die Pfade nach (`trayMoved`).

**Tags (#16):** `TagField.svelte` in `PhotoInfo` bekommt ein `Tagging`
(gemeinsame Tags, `partial`, Schreibrecht, Rückrufe) von `+page.svelte`:
in der Einzelansicht für das gezeigte Foto, im Raster für die Auswahl.
`changeTags` in `folder.svelte.ts` zeigt die Änderung sofort (`withTag`,
wie `sidecar.rs`), schreibt über `update_sidecars` (`addTag`, `removeTag`)
und legt einen Schritt `tags` in die Rückgängig-Liste; ⌘Z schreibt die
alten Listen mit `setTags` zurück. Schlägt das Schreiben fehl, liest
`sidecar_fields` den Stand neu. Vorschläge kommen beim Fokus aus
`known_tags` (Index) über ein `<datalist>`. Die Tastatur der Einzelansicht
lässt Eingaben in Textfeldern durch (`isTextField`).

**Unterordner (#14):** `scan_folder` mit `deep` läuft über `scan_with` durch
alle Unterordner (`is_listed_folder`: keine Links, keine versteckten Ordner,
keine Pakete) und nennt deren Fotos mit dem Pfad darunter
(`2023/Urlaub/IMG_1.jpg`). So bleibt `folder.path + "/" + name` der volle
Pfad, und alle Befehle mit `(folder, names)` funktionieren weiter;
`split_name` teilt, wo ein Befehl den echten Ordner braucht (Papierkorb mit
Begleitdateien, Index). Jeder Scan hat eine Nummer (`SCAN`); ein neuer Scan
oder `cancel_scan` (beim Schließen) hält den alten an. Im Frontend sortiert
`groupByDir` nach der Sortierung stabil nach Ordnern (der Ordner selbst
zuerst), und `sectionLayout` in `grid/layout.ts` legt eine Überschrift
(`HEADING_HEIGHT`) vor jede Gruppe; jede Gruppe beginnt eine neue Zeile.
`visibleRows`, `scrollTopFor` und `moveSelection` rechnen mit den Zeilen
(Binärsuche nach `top`), ↑/↓ behalten die Spalte über Überschriften hinweg.
Die Checkbox steht als `subfolders` in `.lichtkasten`; `watch_folder` mit
`deep` beobachtet dann rekursiv.

**Index:** `index.rs` hält in `~/Library/Caches/<identifier>/index.sqlite`
(rusqlite mit gebündeltem SQLite, WAL), was aus Dateien und Begleitdateien
gelesen wurde: je Foto Größe, mtime, Aufnahmedatum, Ort (`lat`, `lon`),
Tags, Alben und die mtime der Begleitdatei, dazu die Messwerte von
„Aufräumen“ (`PRAGMA user_version` 3; die Migration von 2 setzt die mtime
zurück, damit bekannte Fotos ihren Ort bekommen). Er ist nur Cache: Ist die
Datei kaputt oder von einer anderen Version, wird sie gelöscht und neu
aufgebaut. Ein Hintergrund-Thread arbeitet eine Warteschlange von Ordnern ab:
`scan_folder` stellt den offenen Ordner nach vorn (`read_first`), beim Start
kommen zuletzt geöffnete und gemerkte dazu, die Fotoordner samt allen
Unterordnern (`read_known`, `folders_below` in einem eigenen Thread; ebenso
`read_tree` beim Hinzufügen eines Fotoordners), `fs://changed` stößt die Nachlese
an (`read_later`). Gelesen wird nur, was sich geändert hat: der Dateikopf
über `ImageBackend::info` bei neuer Größe oder mtime, die Begleitdatei bei
neuer mtime. Verschwundene Fotos fliegen raus. Aufnahmedaten gehen in Paketen
als `index://updated` (`{folder, entries: [{name, taken, place}]}`) ans Hauptfenster
und werden mit `onIndexUpdated` eingepflegt; was der Index schon weiß,
liefert `scan_folder` gleich im `Entry`. Ändert Lichtkasten Begleitdateien,
liest `sidecars_changed` sie neu ein und schickt `index://albums`. Abfragen:
`known_albums` (ID, Name, Anzahl), `album_photos` (Pfade), `known_tags`
(Tag, Anzahl, häufigste zuerst), `photos_under` (alle Fotos unter den
Fotoordnern mit Datum und Ort), `known_of` (Datum und Koordinaten zu Pfaden).

**Ortsnamen (#85):** `places.rs` liest `resources/places.bin` (im Bundle
`Resources/places.bin`, Pfad per `places::set_path` beim Start, in Tests
aus `CARGO_MANIFEST_DIR`) beim ersten Bedarf: rund 170.000 Orte ab 1.000
Einwohnern aus GeoNames (CC BY 4.0) mit Region und Land, Namen englisch
und deutsch. Stadtteile (PPLX, etwa Warnemünde) tragen im Format v2 den
Verweis auf ihre Stadt (gleiche Region, bis 25 km, mehr Einwohner, die
meisten gemeinsamen Verwaltungscodes); `Place.district` ist dann der
Stadtteil, `city` die Stadt. Stadtteile ohne gefundene Stadt fehlen. `place_at(lat, lon)` sucht in Ringen um Quadrate von 0,2° den
nächsten Ort: bis 30 km mit Ortsnamen, bis 100 km nur Region und Land,
sonst nichts. Ergebnisse merkt sich ein kleiner Speicher je etwa 500 m,
gespeichert wird der Ort nirgends: `Entry.place` füllen `scan_folder`,
`index://updated`, `timeline_entries` und `collection_entries` aus den
Koordinaten des Index, `MapPoint.place` die Karte. Das Frontend zeigt den
Namen in der Sprache der App (`formatPlace`, Länder über
`Intl.DisplayNames`), die Suche findet beide Sprachen. Die Datei ist
eingecheckt; neu bauen mit `scripts/make-places.sh` (lädt etwa 220 MB,
`PLACES_CACHE=<dir>` behält die Downloads), Stand: Dezember 2026.

**Live und Motion Photos (#86):** `motion.rs`. `live_pairs` findet in den
Namen eines Ordners Paare aus Foto (HEIC, HEIF, JPG, JPEG) und genau einer
`.mov` mit gleichem Stamm (Groß- und Kleinschreibung egal, bei HEIC und JPG
nimmt das HEIC das Video). `scan_dir`, `entries_at` und `entry_at` setzen
`Entry.live` und lassen das Video weg, `stat` zählt es nicht mit. Das Video
ist ein Begleiter wie die Sidecars: `trash::own_sidecars` gibt es samt
`IMG_1.MOV.xmp` mit zurück, `files::with_sidecars` benennt alles nach dem
Stamm um (`IMG_1.MOV` → `Strand.MOV`), so gehen Umbenennen, Verschieben,
Kopieren, Papierkorb und Widerrufen gemeinsam. `embedded_video` liest den
XMP-Kopf (256 KB) eines JPEG: `Camera:MotionPhoto` mit
`Container:Item Item:Semantic="MotionPhoto" Item:Length` oder
`GCamera:MicroVideo`/`MicroVideoOffset`, und prüft, dass dort ein `ftyp`
beginnt. Der Index merkt sich das in `photos.motion` (Schema 8, JPEGs
werden einmal neu gelesen) und schickt `motion` mit `index://updated`.
`lk-video://…?motion=1` liefert nur den Videoteil als eigene Datei.
Einsortieren (`Group.motion`) hängt bei Namen nach Datum `.MP` vor die
Endung. Im Frontend: Ringe in `PhotoGrid`, nach 400 ms Verweilen spielt dort
ein `video.motion` in der Zelle, nach derselben Pause auch bei Auswahl per
Klick oder Pfeiltaste (`choose`, `playsOnSelect`, #121; nicht bei „Bewegung
reduzieren“); in `SingleView` als Schleife, stumm bis zum Ton-Knopf
(`liveSound`, gilt bis zum Beenden), nur auf Anforderung (#89): Klick auf
`live-badge` (sitzt in der Ecke des Fotos, `badgeAt` aus `shown`), Leertaste oder L (die Leertaste schließt hier also
nicht, wie bei Videos). Die URL baut `src/lib/view/motion.ts`.

**Kopieren (#115):** `handover.rs`. `files_for` gibt nie das Original
heraus, wenn es anders geht: bearbeitete Fotos als JPEG (`edited_copy_in`),
alles andere als APFS-Klon (`clonefile`) unter `…/Caches/…/handover/`,
geleert beim Start. Grund: ⌥⌘V im Finder verschiebt. Auf anderen Platten und
bei Platzhaltern aus der Cloud (`SF_DATALESS`) geht der Pfad des Originals
hinaus. In der Zwischenablage liegen Datei-URLs, bei einem einzelnen Foto
dazu ein PNG, das erst gerechnet wird, wenn ein Programm es verlangt. ⌘C ist
ein eigener Menüeintrag: Im Hauptfenster entscheidet `onCopy`, ob Text oder
Fotos gemeint sind, für Text löst Rust `copy:` aus.

**Teilen (#116):** `share_files` in `handover.rs` öffnet mit denselben
Dateien den `NSSharingServicePicker`, unter dem Knopf (`ShareIcon.svelte`, im
Kopf von Raster und Einzelansicht) oder am Zeiger. Knopf und Eintrag gibt es
nur auf macOS (`sharing` in `+page.svelte`).

**Instagram (#118):** Die Website nimmt ein hineingezogenes Foto an, ein
eingefügtes nicht (geprüft Dezember 2026). `postOnInstagram` öffnet sie
deshalb nur und nennt den Handgriff; das Foto kommt über das normale
Herausziehen (`drag.rs`) an.

**Freigabelink aus Nextcloud (#117):** `nextcloud/mod.rs` (Ordner erkennen,
Zuordnung, Konten, Befehle) und `nextcloud/server.rs` (HTTP). Der Client auf
dem Mac nimmt nur Verbindungen von Nextcloud signierter Programme an, darum
fragt Lichtkasten den Server. `root_of` erkennt den Ordner an
`~/Library/CloudStorage/Nextcloud…` oder an `.sync_*.db`. Angemeldet wird je
Ordner mit Login Flow v2; App-Passwort im Schlüsselbund (Dienst
`<identifier>.nextcloud`), der Rest in `state.json` unter
`nextcloudAccounts`. Ein synchronisierter Ordner kann auf dem Server überall
liegen: `find_prefix` sucht einmal die Stelle, deren Inhalt passt, und nimmt
nur einen eindeutigen Treffer. `checked` vergleicht vor jedem Link Art und
Größe, damit nie eine andere Datei freigegeben wird. Nur `https`, keine
Umleitung auf einen anderen Rechner. `link` nimmt einen vorhandenen Link nur,
wenn er kein Passwort hat und nichts als Ansehen erlaubt. Oberfläche:
`linkRequest` (`nextcloud.svelte.ts`), `NextcloudDialog.svelte`, Abmelden in
`PrivacySection.svelte`. Die Tests sprechen mit einem kleinen Server im Test.

**Drucken (#82):** `PrintDialog.svelte` (Aufteilung, Ränder, Vorschau aus
den Vorschaubildern), die Seitenaufteilung rein in `src/lib/print/layout.ts`.
`PrintPages.svelte` hängt die Seiten ans Ende von `<body>`; `@media print`
blendet alles andere aus. WKWebView druckt in Papierbreite, aber `vh` und
die Media-Query `orientation` beschreiben dabei das Fenster, nicht das
Papier. Deshalb setzt `print_paper` die Ausrichtung in `NSPrintInfo` (die
wry beim Drucken nimmt) und gibt die Papiergröße zurück; jede Seite ist
`width: 100%` mit `aspect-ratio` des Papiers (2 pt kürzer gegen Rundung),
der Rand 12 mm als Prozent der Breite. Geprüft mit einem WKWebView-Druck in
eine PDF. Die Fotos kommen über `lk-image` mit `&e=` (bearbeitet wie
beim Export). Sind alle geladen, öffnet `print_page` (`WebviewWindow::print`,
WKWebView `printOperationWithPrintInfo`) den Druckdialog von macOS.
`--paper`/`--paper-text` sind in beiden Schemata weiß und schwarz.

**Videos kürzen (#81):** `video_trim.rs`. `AVAssetExportSession` mit
`AVAssetExportPresetPassthrough` und `timeRange` kopiert den Bereich ohne
Neukodieren (der Anfang rastet auf das Schlüsselbild davor), Container wie
das Original (mov, mp4, m4v). Geschrieben wird in eine versteckte Datei im
Zielordner, dann per `hard_link` (sonst `create_new` und Kopieren) an den
Namen: nie überschreiben. `clip.mov.xmp` eines anderen Programms geht als
`clip (gekürzt).mov.xmp` mit. Die Leiste ist `TrimBar.svelte`, die Regeln
für die Griffe stehen rein in `src/lib/view/trim.ts`. Der echte Test
(`cargo test trims_a_real_video -- --ignored`) erzeugt sein Video mit
`scripts/make-test-video.swift`.

**An diesem Tag (#83):** `onThisDay` in `timeline.ts` sucht aus den
Einträgen der Zeitleiste die Fotos mit Aufnahmedatum vom heutigen Tag
früherer Jahre (am 28. Februar eines Gemeinjahrs auch den 29.).
Es ist eine eigene Übersicht (`Overview` „day“ in `OverviewList`, Menü
Darstellung): die Sammlung `day` holt `timeline_entries` und filtert mit
`onThisDay`, das Raster gruppiert nach `dayYearKey` („vor 3 Jahren · 2023“).
Der Switch „Genau | ± 3 Tage“ (#111, Einstellung `dayRange`, Standard
`exact`) nimmt die Tage drumherum dazu (`DAYS_AROUND`). Ein Foto zählt dann
zum nächstgelegenen Jahrestag: Am 30. Dezember 2026 steht ein Foto vom
1. Januar 2026 unter 2025.
Der Kalender (#112, `DayPicker.svelte`, natives Popover) wählt einen anderen
Tag, ohne Jahr. Er steht als `day` in der Sammlung und wird nicht gespeichert;
ohne ihn gilt heute. Ist der gewählte Tag dieses Jahr schon vorbei, zählt das
laufende Jahr mit („dieses Jahr · 2026“).
Um Mitternacht öffnet sie sich für den neuen Tag neu.

**Fotoordner (#47):** `photo_folders.rs` hält die Liste unter `photoFolders`
in `state.json`; fehlt der Schlüssel, gilt der Ordner Bilder
(`picture_dir`), eine selbst geleerte Liste bleibt leer. Ein Ordner in
einem vorhandenen kommt nicht dazu, ein übergeordneter ersetzt seine
Unterordner (`with_added`). Befehle `photo_folders`, `add_photo_folder`,
`remove_photo_folder`, Event `photo-folders://changed` an alle Fenster.
Ohne übergebenen Ordner (`take_pending_open` liefert nichts) startet die App
mit der Zeitleiste (#56). Zeitleiste, Karte und Personen fragen nur die Fotoordner ab
(`photo_folders::roots`); gemerkte Ordner sind reine Lesezeichen. Im
Frontend: `photo-folders.svelte.ts`, Einstellungen › Fotoordner
(`PhotoFoldersSection`), `NoPhotoFolders` in leeren Übersichten,
„Zu den Fotoordnern hinzufügen“ im Kontextmenü eines Ordners.

**Sammlungen (#31):** Zeitleiste, später Ort (#29) und Person (#28) sind
wie ein Album ein virtueller Ordner „/“ mit Namen relativ dazu
(`folder.collection`, `openCollection`, `isVirtual()` für alles, was Album
und Sammlung gemeinsam haben). `timeline_entries` holt die Pfade aus
`photos_under` und die Einträge über `folder::entries_at`, das jeden Ordner
nur einmal liest (auch für Alben); `collection_entries` nimmt Pfade. Bei
18.000 Fotos braucht `timeline_entries` warm etwa 60 ms; den Index füllen
dauert beim ersten Mal etwa 20 s im Hintergrund
(`LK_TIMELINE=<dir> cargo test --release timeline_timing -- --ignored --nocapture`).
Neue Daten des Index lesen die Zeitleiste nach `TIMELINE_CALM_MS` neu.
`PhotoGrid` gruppiert dort mit `groupOf` (`monthKey` aus `timeline.ts`)
statt nach Ordner, solange nach Datum sortiert ist, und zeigt mit
`scrubber` die Jahre am rechten Rand (`yearMarks`, `markAt`). „Im Ordner
zeigen“ öffnet den echten Ordner mit `openFolder(dir, { select })`. Die
Seitenleiste hat oben den Abschnitt „Übersicht“ (`OverviewList`), das Menü
Darstellung den Eintrag „Zeitleiste“ (`menu://timeline`).

**Karte (#29):** `MapView.svelte` mit MapLibre GL (BSD-3-Clause, per
`import()` erst geladen, wenn die Karte startet). Der Kartenstil steht als
`STYLE_URL` in `src/lib/map/style.ts` (OpenFreeMap „liberty“); die CSP in
`tauri.conf.json` erlaubt genau diesen Host in `connect-src` und `img-src`,
dazu `worker-src blob:` für den Worker von MapLibre (`points.test.ts` prüft
beides). Vor der Zustimmung (`mapAllowed`, Einstellungen › Datenschutz,
`PrivacySection`) wird nichts geladen. `map_points` liefert die Fotos der
Fotoordner mit Ort aus dem Index (ohne 0/0 und ungültige Werte).
Bündel macht die GeoJSON-Quelle selbst (`cluster: true`); ein Klick zoomt
mit `getClusterExpansionZoom`.

Die Karte ist eine Sammlung wie die Zeitleiste (`Collection.kind: "map"`,
#103). `openCollection` liest zuerst die Orte (`folder.points`), dann die
Einträge dazu (`collection_entries`). Der Ausschnitt steht als Namensmenge
in `folder.within`: `MapView` setzt ihn nach jeder Bewegung mit `setWithin`,
`visible()` filtert damit, und die Auswahl behält nur, was noch zu sehen
ist. Auswahl, Sterne, Kontextmenü, Ziehen und Menübefehle sind dadurch
dieselben wie überall. Ohne Netz oder Zustimmung bleibt `within` `null`, und
alle Fotos sind da. Das Raster kommt als Snippet `grid` aus `+page.svelte`:
in der Anordnung „Raster“ (`mapLayout: "grid"`, #102) neben der Karte, in
„Streifen“ mit `strip` als eine Zeile mit den neuesten 200. Die Markierung
(#101) ist ein `Marker` am Ort des Fotos unter dem Zeiger, sonst des
ausgewählten. Suche, Sortierung, Zoom und „…“ kommen als Snippet `toolset`;
beim Suchen zeichnet die Karte nur die Treffer (`found()`, auch außerhalb
des Ausschnitts), und das Raster hat seine eigene Größe (`mapThumbSize`).
„Zurück“ stellt Kartenausschnitt (`lastView` im Modul-Skript
von `MapView`), `within`, Auswahl und Scrollstelle wieder her.

Farben bekommt MapLibre als `rgb(…)` über `tokenColour`
(`style.ts`): Der Akzent von macOS ist `color-mix()` und käme sonst als
`color(srgb …)` an, das MapLibre nicht liest.

**Kleine Karte (#48):** `MiniMap.svelte` in `PhotoInfo` bei Fotos mit Ort,
nur mit derselben Zustimmung `mapAllowed` (vorher ein Knopf „Karte
laden“). Nicht bedienbar (`interactive: false`), Zoom `PLACE_ZOOM`; beim
Fotowechsel nur `jumpTo` und `setData`. Ohne Netz blendet sie sich aus. Ein
Klick ruft `onshowplace` → `showPlace` in `+page.svelte`, das die große
Karte mit `startMapAtPhoto` dort öffnet.

**Collage (#30):** `CollageDialog.svelte` baut die Vorschau aus
Vorschaubildern mit `collageCells` (`src/lib/edit/collage.ts`); dieselbe
Rechnung steht in `src-tauri/src/edit/collage.rs` (`cells`), die Tests auf
beiden Seiten prüfen dieselben Zahlen. Halber Abstand um die Fläche und
halber um jede Zelle ergibt überall denselben Abstand. `save_collage` fragt
mit dem Sichern-Dialog nach dem Ziel und zeichnet mit Core Graphics in
sRGB: je Foto erst ein winziger Blick auf die Form nach der Bearbeitung,
dann `edit::macos::rendered` in genau der Größe, die die Zelle füllt
(`cover_edge`), mittig beschnitten. Geschrieben wird ein JPEG mit 92 % über
`thumbs::macos::jpeg`, also ohne Metadaten der Fotos, mit
`write_new_file` (nie ersetzen). Echte Fotos ansehen:
`LK_COLLAGE=<dir> LK_COLLAGE_OUT=<file.jpg> cargo test collage_look -- --ignored`.

**Personen (#28):** Aus, bis die Einstellung `faces` an ist (Rust liest sie
beim Start aus `settings.json`, `faces_enable` schaltet um; aus löscht alle
Gesichtsdaten im Cache). Ein eigener Thread mit niedriger Priorität
(`QOS_CLASS_UTILITY`) geht die Fotos der Fotoordner durch, die noch
nicht angesehen oder seither geändert sind (`store::pending`, Tabelle
`face_scans`), angestoßen von `faces::kick` nach jedem gelesenen Ordner und
bei jeder Änderung der Fotoordner. `faces/macos.rs` (#50): `VNDetectFaceLandmarksRequest` auf der
1280-px-Fassung findet Gesichter mit Landmarken,
`VNDetectFaceCaptureQualityRequest` (mit `inputFaceObservations`) misst
deren Güte; Gesichter unter 4 % der Bildhöhe und ohne Landmarken fallen
weg. Pupillen, Nasenspitze (tiefster Punkt von `noseCrest`) und
Mundwinkel gehen an `faces/align.rs` (pur): Ähnlichkeitstransformation
nach Umeyama auf das 112×112-Raster von ArcFace/SFace, bilinear aus dem
RGBA-Puffer, RGB 0–255 als NCHW. `faces/model.rs` rechnet daraus mit
`tract-onnx` die 128 Werte von SFace (opencv_zoo, Apache-2.0; Datei
`Resources/models/sface.onnx`, Pfad aus `resource_dir` bei `faces::start`,
sonst `src-tauri/resources/models`); fehlt das Modell, sucht der Worker
nicht. Tabelle `faces` (Bereich von oben links, Güte, Merkmale),
`face_rejects` für „Nicht diese Person“ (nur Cache). Etwa 65 ms je Foto.
Schema 5 leert den Gesichter-Cache einmal (alte Merkmale passen nicht),
Schema 6 sieht Fotos ohne Gesicht noch einmal an. Scheitert das Modell an
einem Foto, gilt es nicht als „ohne Gesichter“, sondern kommt beim nächsten
Durchgang wieder dran; das Modell wird ganz in den Speicher gelesen, nicht
gemappt.
Vorher (#28) waren es Apples allgemeine Bildmerkmale, die Personen kaum
trennten.
`people::people`: Namen aus den Sidecars (`mwg-rs:Regions`, Index-Spalte
`regions`, Schema 4) sind die Wahrheit und werden Gesichtern mit Überlappung
≥ `SAME_FACE` zugeordnet; Gesichter, die einem **Teil** einer benannten
Person näher als `SAME_PERSON` (1,05, an Kontaktbögen echter Fotos gewählt)
sind, kommen dazu (#49: `parts` zerlegt die benannten Gesichter selbst mit
`groups`, damit Kind und Erwachsener je eine eigene Mitte haben, statt eines
Durchschnitts über alle Jahre); der Rest wird mit `groups` gruppiert, ab `GROUP_MIN` (3)
Gesichtern eine „Unbenannte Person“. 9.000 Gesichter brauchen im Release-Build
etwa 0,4 s (`people_timing`). `name_faces` schreibt Namen als Region (Typ
Face, MWG-Mitte, `AppliedToDimensions` aus den Pixeln des Fotos) in die
Sidecars (`Change::Face`), `reject_face` nimmt den Namen dort weg und merkt
sich die Ablehnung. Unbenannte Gruppen, deren Mitte einem Teil näher als
`SUGGEST` (1,15) liegt, sind Vorschläge für die nächste Person
(`Person.suggested`, `person_suggestions`, höchstens `SUGGEST_MAX`); „Nein“
ruft `reject_faces` (nur Cache, keine Namen im Sidecar). „Personen
markieren …“ (#51) im Kontextmenü gewählter Fotos ruft `faces_of_photos`:
Noch nicht angesehene Fotos (`store::needs_look`) werden sofort angesehen
und im Cache abgelegt (Fortschritt `faces://looking`, höchstens
`CHOSEN_MAX` = 500 Fotos), dann gruppiert `people::photo_groups` nur ihre
Gesichter, auch einzelne; Namen kommen frisch aus den Sidecars. Eine
unbenannte Gruppe vergleicht sich mit den Teilen aller benannten Personen
der Fotoordner (`people::named_parts`): näher als `SAME_PERSON` steht der
Name schon im Feld (wie in der Übersicht), näher als `SUGGEST` wird er als
„Ist das …?“ angeboten (`PhotoGroup.suggestion`).
Die Infos (#53) nennen benannte und erkannte Personen eines Fotos:
`src/lib/people.svelte.ts` liest `people_list` einmal (bei laufender Suche
nach `faces://changed` höchstens alle 2 s neu), `peopleByPath` und
`namesInPhoto` in `src/lib/people.ts` verbinden das mit den Namen aus dem
Sidecar. Erkannte Namen (#54) schreibt der Faces-Worker selbst in die
Sidecars (`write_recognised`, nach einem Durchgang mit neuen Gesichtern,
nach `name_faces` und einmal beim Start, über `names_due`):
`people::recognised` liefert Gesichter, die per `SAME_PERSON` zu einer
benannten Person kommen und noch keinen Bereich haben;
`Change::Face { recognised: true }` legt nur neue Bereiche an, mit
`lichtkasten:recognised="True"` (eigene `xmlns` am Bereich,
`Region.recognised`). Die Teile einer Person entstehen nur aus Bereichen
ohne dieses Merkmal, sonst würde eine Person über erkannte Gesichter
abdriften. Ein Name von dir (`recognised: false`) löscht das Merkmal.
Probelauf ohne Schreiben:
`LK_INDEX=<Kopie von index.sqlite> cargo test --release recognised_dry_run -- --ignored --nocapture`.
`NamePeopleDialog.svelte` schreibt über `name_faces` nur geänderte Namen
(`changesOf` in `src/lib/people.ts`). Ausblenden (#52): `faces/hidden.rs`
hält unter `hiddenPeople` in `state.json` Namen und Mitten (`looks`)
unbenannter Gruppen, nicht im Cache, damit es dessen Löschen übersteht;
`analyse` setzt `Person.hidden`, wenn der Name passt oder eine Mitte
näher als `SAME_PERSON` an einem `look` liegt (so auch mit neuen Fotos und
nach dem Benennen), und schlägt ausgeblendete Gruppen nicht vor.
`hide_people(ids, hide)` rechnet die Personen neu aus und trägt sie ein
oder aus. Kalibrieren:
`LK_FACES=<dir> LK_FACES_OUT=<dir> LK_FACES_T=1.05 cargo test --release face_sheets -- --ignored --nocapture`
schreibt einen Kontaktbogen der Gruppen und `aligned.ppm` mit den ersten
ausgerichteten Gesichtern (nur lesend). `SAME_PERSON` 1,05: Von 1,0 bis 1,1
waren die Gruppen gleich und sauber, ab 1,2 mischten sich Fremde;
`SUGGEST` 1,15. Mit deinen Namen:
`LK_INDEX=<Kopie von index.sqlite> LK_FACES_OUT=<dir> cargo test --release named_sheets -- --ignored --nocapture`
zeigt je benannter Person, wie nah unbenannte Gesichter kommen, nach Güte
getrennt, und einen Bogen davon; daraus `MIN_QUALITY` 0,1 (Gesichter mit
Güte 0,1–0,35 innerhalb `SAME_PERSON` waren alle richtig; zwischen 1,05 und
1,15 gemischt, darüber fast nur Fremde). Frontend:
`PeopleView.svelte` (runde Gesichter mit `FaceThumb`, Namen geben,
Zusammenlegen per Ziehen oder ⌘-Klick-Auswahl und „Zusammenlegen …“;
ohne Namen fragt das Ziel nach einem; das Namensfeld schlägt vorhandene
Namen über eine `datalist` vor; `SuggestionsDialog` für „Ist das auch …?“), eine
Person öffnet sich als Sammlung `person` mit ihren Gesichtern, für „Nicht
diese Person“ im Kontextmenü. Einstellungen › Datenschutz schaltet `faces`
und ruft `faces_enable`. `Entry.people` kommt aus dem Sidecar; die Suche
(`filter.ts`) und die Infoleiste zeigen die Namen.

**Suche nach Inhalt (#84,
[Plan](plaene/inhalt-suchen.md)):** `src-tauri/src/labels/` lässt Vision
(`VNClassifyImageRequest`) jedes Foto des Index ansehen, den offenen Ordner
zuerst (`labels::opened` aus `scan_folder`), mit eigenem Thread niedriger
Priorität wie bei den Gesichtern. Behalten wird ein Begriff, den Vision bei
90 % Genauigkeit noch findet (`hasMinimumRecall(0.01, forPrecision: 0.9)`).
Die Kennungen liegen in der Index-Tabelle `labels` (gültig, solange Größe
und mtime zu `photos` passen) und kommen als `Entry.labels` mit dem Ordner,
der Zeitleiste, Alben und Sammlungen. Neue Begriffe kommen über
`index://updated`. Die Oberfläche übersetzt ein Suchwort über
`src/lib/search/labels-de.txt` (deutsch, von Hand) und die Kennung selbst
(englisch) in Kennungen (`labelsFor`): Ein Name trifft, wenn er mit dem Wort
beginnt oder das Wort der Name mit Pluralendung ist. Neue Begriffe einer
macOS-Version meldet der Test `the_german_table_has_every_label`; sie
kommen dann in die Tabelle. Einstellung `labels` (Standard an,
Einstellungen › Datenschutz) ruft `labels_enable`; aus löscht die Tabelle,
und die Suche lässt `labels` weg.

**„…“-Knopf (#94):** Neben dem Zoom über dem Raster öffnet `onMoreMenu`
in `+page.svelte` ein natives Menü (`popup`, unter dem Knopf) mit den
wichtigsten Befehlen der Ansicht. Was aktiv ist, steht in `menuState`, dem
`$derived`, das auch die Menüleiste bekommt (`set_photo_menu`). Ein neuer
Befehl bekommt seine Bedingung dort, nicht doppelt. Die Ordnerbefehle
(einsortieren, merken, Fotoordner, Finder) nur bei echtem Ordner.

**Kontextmenüs:** Das Menü von WebKit erscheint nie: `+layout.svelte`
fängt jedes `contextmenu` auf `window` ab. Was ein eigenes Menü hat, ruft
vorher `preventDefault()` auf (Svelte delegiert `contextmenu` an die Wurzel,
die vor `window` dran ist). Textfelder bekommen Ausschneiden, Kopieren,
Einsetzen und Alles auswählen als `PredefinedMenuItem`. Gebaut werden die
Menüs in `src/lib/contextmenu.ts` (`popup`, `anchorOf`, `isMenuKey`): mit
der Maus am Zeiger, mit ⇧F10 am fokussierten Element. Raster und
Einzelansicht melden nur `onmenu`, den Inhalt baut `+page.svelte`, wo die
Aktionen liegen. Ein Rechtsklick außerhalb der Auswahl wählt erst dieses
Foto (`forMenu` in `selection.ts`). Im Finder zeigen, Mit
Standardprogramm öffnen und Pfad kopieren laufen in Rust (`paths.rs`), damit
der Opener-Bereich des Webviews auf Weblinks beschränkt bleibt; alle Pfade
werden vorher geprüft, ein verschwundener stoppt den Befehl (`gone`).

**Dateizugriff (TCC):** Lichtkasten läuft ohne Sandbox. macOS fragt trotzdem
einmal pro geschütztem Bereich (Schreibtisch, Dokumente, Downloads,
Wechseldatenträger, Netzlaufwerke); die Texte stehen in `Info.plist`
(Deutsch, Entwicklungsregion) und `InfoPlist/<lang>.lproj`. Eine
Ablehnung kommt als EPERM an und wird zu `deniedByMacos` mit einem Button zu
den Systemeinstellungen. Die Freigaben hängen an der Signatur: Der Dev-Build
und ad hoc signierte Builds fragen nach jedem Neubau neu, Releases mit dem
Zertifikat „Apple Development“ nicht.

Geprüft (#3, ad hoc signierter Bundle-Build): Ein Ordner, der über den
Öffnen-Dialog gewählt wird, gilt als Zustimmung. macOS fragt dann nicht
nach, auch nicht für Schreibtisch, Dokumente oder ein eingehängtes Image.
Rückfragen sind nur zu erwarten, wenn Lichtkasten ohne Dialog auf einen
geschützten Ort zugreift, etwa über „Zuletzt geöffnet“ nach einem Neustart
oder beim Überwachen (#11); das wird dort geprüft.

**Befehle und Hauptthread:**
- Ein `#[tauri::command]` ohne `async` läuft auf dem Hauptthread, und solange
  er läuft, zeichnet das Fenster nicht.
- Befehle mit Platten-, Netz-, Prozess- oder Schlüsselbundzugriff sind
  deshalb `async`.
- Was länger dauern kann, läuft zusätzlich über `blocking(…)` in `lib.rs`,
  also auf dem Blocking-Pool.
- Synchron bleiben nur Fenster- und Menübefehle, reine Berechnungen und
  `cancel_*`.
- Weil Befehle so gleichzeitig laufen können: Dateien atomar schreiben
  (Temp-Datei mit eindeutigem Namen, dann umbenennen).

**macOS-Aufrufe auf Hintergrund-Threads:** Vision, Core Image, AVFoundation
und Foundation geben Objekte „autoreleased“ zurück, auch ganze Bildpuffer.
Auf unseren langlebigen Threads (Vorschaubilder, Gesichter, Blocking-Pool)
würden sie erst freigegeben, wenn der Thread endet, also nie (#92). Darum
läuft jeder Aufruf, der ein Bild bearbeitet, über
`thumbs::macos::pooled(|| …)`, einmal pro Bild. Panics fangen dieselben
Stellen mit `catch_unwind` ab; das wirkt, weil das Release-Profil
`panic = "unwind"` nutzt (#91).

**Beenden:** Native Bibliotheken mit statischen Aufräumroutinen (Metal,
ONNX …) können beim Beenden abstürzen, wenn noch ein Thread in ihnen
arbeitet. Dann bei `RunEvent::Exit` erst freigeben bzw. kurz warten. Beim
Neustart nach einem Update (`ExitRequested` mit `RESTART_EXIT_CODE`) startet
Tauri erst nach dem `Exit`-Ereignis neu.

## Gestaltung

- Komponenten verwenden nur die semantischen Variablen aus
  `src/lib/styles/tokens.css` (`--surface`, `--text`, `--accent`,
  `--space-*` …), nie feste Werte.
- Akzentfarbe: `--accent` nur für Flächen mit `--accent-text` darauf
  (abgedunkelt für weiße Schrift), `--accent-ink` für Text, Links und Linien
  auf Fenster und Flächen (im Dunkelmodus aufgehellt). Auf macOS folgt sie
  der Systemakzentfarbe (`AccentColor`).
- Kontrast: Text mindestens 4,5:1, Rahmen und Fokus mindestens 3:1. Auch
  `prefers-contrast: more` und `prefers-reduced-motion` sind abgedeckt.
- Jede Plattform hat eine eigene Theme-Datei mit hell und dunkel:
  `platform/macos.css` jetzt, `windows.css` und `linux.css` später.
  `data-platform` und `data-theme` am `<html>` wählen die Werte aus.
- Das Hauptfenster ist auf macOS transparent; die Seitenleiste malt nichts
  (`--sidebar: transparent`), der Inhalt eine deckende `--surface`. Oben
  hält `.titlebar` mit `data-tauri-drag-region` Platz für die Ampel frei
  (`--titlebar-height`).
- Verhalten, das sich je Plattform unterscheidet (⌘ vs. Strg, Reihenfolge
  der Dialog-Buttons), steht in `src/lib/platform.ts`.
- Keine Mac-exklusiven APIs ohne Ersatz. Mac-Spezifisches in Rust steht
  hinter `#[cfg(target_os = "macos")]`.
- Button-Beschriftungen brechen nie um; wird es eng, bricht die Reihe.
- Jeder Status hat ein Wort und eine Ansage (`announce()`), nie nur Farbe
  oder Spinner.
- Texte: siehe [sprache.md](sprache.md).

## Einstellungen

Gespeichert in `settings.json` im App-Datenordner über `tauri-plugin-store`,
für alle Fenster gemeinsam: Ändert ein Fenster einen Wert, bekommen die
anderen ihn über `onKeyChange`. Jeder gelesene Wert wird geprüft
(`validators`); ein ungültiger behält den Standard. Veraltete Schlüssel
kommen nach `REMOVED` und werden beim Start gelöscht.

Das Fenster (`routes/settings/+page.svelte`) hat links die Bereiche (ARIA-
Tabs, ↑/↓, Pos1, Ende), rechts nur den gewählten. `open_settings` nimmt
optional `section`: Ein neues Fenster öffnet `settings?section=…`, ein
offenes bekommt das Event `settings://section`. Neue Bereiche in
`SECTIONS` (Svelte) und `SETTINGS_SECTIONS` (`lib.rs`) eintragen.

**Ein Lichtkasten für alle Bereiche:** Jeder Bereich ist aufgebaut wie die
macOS-Systemeinstellungen: Titel, Einleitung, dann Gruppen aus Zeilen. Die
Klassen stehen in `src/lib/styles/settings.css` (nur unter `.settings`):
`.pane`, `.rows-group` mit `.rows__title` und `.rows__note`, `.rows` als
Kasten, `.row` als Zeile (Beschriftung links, Bedienelement rechts),
`.row__text` mit `.row__label` und `.row__hint`, `.row__actions` für
Buttons. Gibt es zu einem Eintrag Details, wird die Zeile ein `.row--link`
mit `.chevron` und öffnet eine Unterseite. Keine eigenen Kästen und
Innenränder in den Bereichen.

**Switch oder Checkbox (#95):** Eine Einstellung, die etwas ein- oder
ausschaltet, ist ein Switch wie in den macOS-Systemeinstellungen:
`<input type="checkbox" class="switch" role="switch">`, Stil in `base.css`.
Es bleibt eine native Checkbox, also gehen Leertaste, `checked` und
VoiceOver („Schalter, ein“) wie gewohnt. Checkboxen bleiben für eine
Auswahl in Dialogen (Export, Drucken, Bearbeiten) und für „Mit
Unterordnern“ über dem Raster.

**Farbschema und Sprache:** `colourScheme` (`system`/`light`/`dark`) und
`uiLanguage` (`system`/`de`/`en`), Standard jeweils „System“. `theme.ts`
setzt `data-theme` und das native Fenster-Theme (`setTheme`, `null` =
System) und folgt bei „System“ `prefers-color-scheme` live. Während des
Wechsels sind Übergänge abgeschaltet (`data-theme-switching`), sonst
bleiben Buttons in Fenstern im Hintergrund sekundenlang in der alten Farbe.
Die Systemsprache meldet Rust (`system_locale`), weil `navigator.language`
im Webview der Sprache des App-Bundles folgt. Das Menü baut Rust beim Start
in der Systemsprache; weicht die gewählte Sprache ab, baut das Hauptfenster
es über `set_menu_language` neu. Für das erste Zeichnen spiegelt
`settings.svelte.ts` `colourScheme` und `uiLanguage`, das Layout die
Systemsprache in `localStorage`, weil `theme-init.js` synchron laufen muss.

**Updates:** `checkForUpdates` (Standard an). `lib/update/updater.svelte.ts`
hält den Zustand (`idle`, `checking`, `current`, `available`, `downloading`,
`ready`, `failed`). Das Hauptfenster sucht einmal nach dem Laden der
Einstellungen, still und nicht im Dev-Modus; ein Fehler (offline) zeigt
nichts. Der Hinweis steht unten in der Seitenleiste (`UpdateNotice`). Vor
dem Neustart fragt `install()` nach, wenn `updater.busy()` `running` oder
`unsaved` meldet, und ruft `updater.beforeRestart()`: beides setzt das
Hauptfenster, sobald die App etwas zu verlieren hat. Fehler werden nach
Ursache erklärt (aus der `.dmg` gestartet, fehlende Rechte, Signatur). „Jetzt
suchen“ in den Einstellungen schickt bei einem Fund `update://found`,
„Installieren“ schickt `update://install` ans Hauptfenster (es kommt nach
vorn und installiert mit derselben Nachfrage) und schließt die
Einstellungen.

Mit `installUpdates` (Standard an, wirkt nur zusammen mit `checkForUpdates`)
installieren sich Updates selbst: Die stille Suche im Hauptfenster gibt den
Fund an `update_prepare` (`update.rs`), das ihn im Hintergrund lädt, prüft und
im Speicher hält (Zustände `preparing`, `prepared`). `install_prepared` ersetzt
die App bei `RunEvent::Exit`, als Letztes nach dem eigenen Aufräumen der App;
„Jetzt neu starten“ löst nur den Neustart aus. Es kommt nie ein Passwortdialog:
Darf die App sich nicht selbst ersetzen, bleibt es beim Hinweis mit
„Installieren“. Scheitert das Installieren beim Beenden, steht die Version in
`update-failed.txt` im Datenordner und wird nur noch von Hand angeboten.
Ausschalten verwirft das Geladene (`update_discard`). Nur macOS. Will eine App
einen anderen Zeitpunkt, ruft sie `install_prepared` bzw. den Neustart dort auf.

Schlüssel, `latest.json` und Release: siehe
[build.md](build.md#updates).

**Größe der Vorschaubilder:** `thumbSize` (Zellkante in CSS-Pixeln, 80 bis
320, Standard 160). Kein Eintrag im Einstellungsfenster: Der Regler über dem
Raster ist ihr einziger Ort. Beim Ziehen ändert sich nur der Zustand,
gespeichert wird beim Loslassen.

**Informationen in der Einzelansicht:** `showInfo` (Standard aus). Auch
ohne Eintrag im Einstellungsfenster: ⌘I schaltet um und merkt es sich.
