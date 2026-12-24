# Grundlagen: Fotos im Ordner ansehen, ordnen, bearbeiten

Ticket: #1

## Ziel

Lichtkasten ist ein schneller Bildbetrachter mit leichter Fotoverwaltung. Er
arbeitet direkt mit den Bilddateien in ihren Ordnern, nach dem Vorbild des
alten Picasa im Ansatz, nicht im Aussehen. Das Grundprinzip steht verbindlich
in [CLAUDE.md](../../CLAUDE.md):

- Die Dateien bleiben, wo sie sind: keine Bibliothek, kein Import.
- Was in der App gesetzt wird, liegt als Begleitdatei neben den Bildern.
- Der Cache unter `~/Library/Caches` ist löschbar und nie die Quelle der
  Wahrheit.
- Originale werden nie verändert. Verschieben, Umbenennen und Löschen gibt es
  nur auf ausdrücklichen Befehl, Löschen nur in den Papierkorb. Neue
  Bilddateien entstehen nur durch Exportieren, Als Kopie speichern,
  Einsortieren und Kopieren (⌥-Ziehen auf einen Ordner, #74); Herausziehen
  aus dem Fenster gilt als Export ([drag-and-drop.md](drag-and-drop.md)).

Nicht Teil der App: eigene Bibliothek oder Import, Cloud, Sync, Konto,
Hochladen, Teilen in sozialen Netzen, RAW-Entwicklung für Profis, Mediathek
von Apple Fotos.

**Zielgruppe:** Menschen, die Fotos als Hobby machen und sammeln, bewusst
kein Profi-Werkzeug (Regeln in [CLAUDE.md](../../CLAUDE.md)). Maßstab für
Umfang und Tiefe ist Apple Fotos, nicht Lightroom. Für die Tickets heißt das:

- Bearbeitung (#20–#23): Regler etwa im Umfang von „Anpassen“ in Apple
  Fotos, erst der Ein-Klick-Weg („Automatischer Kontrast“,
  „Automatische Farbe“), Regler als zweiter Schritt, keine Kurven, Ebenen
  oder Masken.
- Export (#25): wenige Voreinstellungen mit Alltagsnamen (etwa „Für E-Mail“,
  „Zum Ausdrucken“, „Originalgröße“). Größe und Qualität lassen sich trotzdem
  frei einstellen.
- EXIF (#8): die verständlichen Angaben zuerst, Fachangaben aufklappbar.
- RAW: nur ansehen, keine Entwicklung.

## Entscheidungen

### 1. Begleitdaten: XMP pro Bild, höchstens eine Ordnerdatei für Ordner-Einstellungen

- **Bilddaten stehen in XMP-Sidecars `bild.jpg.xmp`** (Konvention von
  darktable und digiKam). Der Name ist eindeutig, auch wenn `IMG_1.jpg` und
  `IMG_1.CR2` nebeneinander liegen.
  - Sterne in `xmp:Rating`, Tags in `dc:subject`, die Bildunterschrift
    (#80) in `dc:description` als `rdf:Alt` (geschrieben wird das Element
    `x-default`, andere Sprachen bleiben stehen): Standardfelder, die auch
    andere Programme lesen.
  - Bearbeitungen und Albenzugehörigkeit im eigenen Namensraum
    `lichtkasten:`. Die Bearbeitung ist ein Rezept als Liste von Schritten,
    die Albenzugehörigkeit steht als ID und Name.
- **Ein Sidecar entsteht erst, wenn ein Bild Daten bekommt.** Ein Ordner mit
  50.000 Bildern bekommt also keine 50.000 Zusatzdateien.
- **Fremde Sidecars:** `bild.xmp` (Lightroom, Capture One) liest Lichtkasten
  für Sterne und Tags, wenn es kein eigenes gibt. Hinein schreibt es nie,
  sondern legt dann `bild.jpg.xmp` an. Existieren beide, gilt das eigene.
- **Schreiben:**
  - Unbekannte Inhalte bleiben erhalten (Rundlauf-Tests).
  - Geschrieben wird atomar: erst in eine temporäre Datei, dann umbenennen.
  - Die Datei wird nur angefasst, wenn sich etwas ändert.
- **Ordnerdatei `.lichtkasten`** (versteckt, JSON), nur für
  Ordner-Einstellungen wie Sortierung oder Titelbild. Bilddaten stehen nie
  doppelt darin, sonst gäbe es zwei Quellen, die sich widersprechen können.
  Für prio-a wird sie nicht gebraucht.
- **Alben sind virtuell.** Die Mitgliedschaft steht im Sidecar jedes Bildes,
  die Albenliste baut der Index aus allen bekannten Ordnern auf.
  - Einschränkung: Ein Album zeigt nur Bilder aus Ordnern, die Lichtkasten
    kennt, also gemerkte oder zuletzt geöffnete. Das muss in die README.
- **XMP-Modul:** ein eigenes kleines Modul auf `quick-xml` (MIT). Das
  Adobe XMP Toolkit wäre viel C++ für wenige Felder.

### 2. Ordner ohne Schreibrecht

- **Prüfung beim Öffnen, ohne zu schreiben** (geändert in #3): `statfs`
  (Volume schreibgeschützt eingehängt) und `access(W_OK)`. Eine Testdatei
  würde bei jedem Öffnen Dropbox, iCloud oder Time Machine anstoßen.
  `access()` kann auf Netzlaufwerken zu optimistisch sein; das letzte Wort
  hat deshalb der erste echte Schreibvorgang (#12). Scheitert er, gilt der
  Ordner ab dann als schreibgeschützt.
- **Was in einem schreibgeschützten Ordner geht:**
  - Ansehen, blättern, zoomen, EXIF.
  - Bilder in die Ablage legen.
  - Exportieren (in einen anderen Ordner) und Diashow.
  - Vorhandene Sidecars werden gelesen und angezeigt.
- **Was gesperrt ist:** Sterne, Tags, Alben und Bearbeitungen. Ein ruhiger
  Hinweis sagt, warum, und was du tun kannst.
- **Kein Ausweichen in den Cache**, denn der ist nie die Quelle der
  Wahrheit. Eine Schattenablage ist als `später` vorgemerkt (#32).
- **Schlägt ein Schreibvorgang fehl** (Karte gezogen, Netz weg), bleibt die
  Änderung sichtbar markiert, bis sie geschrieben oder verworfen ist.

### 3. HEIC, RAW, Video: Frameworks von macOS

- **ImageIO** über `objc2-image-io`, `objc2-core-graphics` und
  `objc2-foundation` (MIT/Apache/Zlib).
  - Formate: JPEG, PNG, HEIC/HEIF, TIFF, GIF, WebP und die RAW-Formate, die
    macOS kennt.
  - Vorschaubilder aus `CGImageSourceCreateThumbnailAtIndex`, bevorzugt aus
    dem eingebetteten Vorschaubild.
  - EXIF und GPS aus `CGImageSourceCopyPropertiesAtIndex`.
  - RAW wird nur angezeigt, mit der Standardentwicklung von macOS, ohne
    Regler zur Entwicklung.
- **Core Image** für Vorschau und Export der Bearbeitung, damit beides
  gleich aussieht. Die Filter dafür:
  - Auto-Verbesserung und rote Augen: `autoAdjustmentFilters`
  - Lichter und Schatten: `CIHighlightShadowAdjust`
  - Farbtemperatur: `CITemperatureAndTint`
  - Schwarzweiß, Sepia, Schärfen: `CIPhotoEffectMono`, `CISepiaTone`,
    `CISharpenLuminance`
  - Zuschneiden und Drehen über Transformationen
- **AVFoundation** für Vorschaubilder von Videos. Abgespielt wird mit
  `<video>` im WebView.
- **Auslieferung ans WebView:**
  - Bilder kommen über eigene URI-Schemata (`lk-thumb://`, `lk-image://`).
    Die CSP wird dafür gezielt erweitert.
  - HEIC und RAW werden als JPEG in Bildschirmgröße geliefert.
- **Schnittstelle `ImageBackend`** in Rust, damit Windows und Linux später
  ein eigenes Backend bekommen können (#33).
- **Bewusst nicht:** libheif, libraw, ffmpeg (Lizenzen, Größe).

### 4. Schnell bei 50.000+ Bildern

- **Einlesen in Rust** mit `readdir`, ohne die Dateien zu öffnen.
  - Die Ergebnisse gehen in Paketen über einen Tauri-`Channel` ans Raster,
    das schon beim ersten Paket etwas zeigt.
  - Sidecars stehen in derselben Liste. Ob eins existiert, kostet also nichts
    extra.
- **Virtuelles Raster:** Im DOM stehen nur die sichtbaren Zeilen plus ein
  Puffer. Die Zellgröße ist fest und folgt dem Regler.
- **Vorschaubilder auf Abruf:**
  - Eine Prioritätswarteschlange lädt Sichtbares zuerst. Was weggescrollt
    ist, wird abgebrochen.
  - Es arbeiten so viele Worker wie Kerne.
  - Cache in `~/Library/Caches/com.martin-gude.lichtkasten/thumbs/`,
    Schlüssel aus Pfad-Hash, Größe und mtime, zwei Größenstufen
    (entschieden in #6: 320 und 640 px an der langen Kante).
- **Index als SQLite** (`rusqlite` mit `bundled`), ebenfalls im Cache.
  - Inhalt: Pfad, Größe, mtime, Aufnahmedatum, Maße, Sterne, Tags, Alben.
  - Wofür: Sortieren nach Datum, Suche und Alben, ohne 50.000 Dateien zu
    öffnen. Die Metadaten füllt ein Hintergrundlauf.
  - Bis das Aufnahmedatum eines Bildes gelesen ist, sortiert es nach mtime.
  - Fehlt der Index, wird er neu aufgebaut, ohne dass Daten verloren gehen.
- **Messpunkt:** ein synthetischer Ordner mit 50.000 Dateien. Ziel: erstes
  Bild in unter 0,5 s sichtbar, Scrollen ohne Ruckeln.

### 5. Sandbox und Dateizugriff (TCC)

TCC ist die Zugriffskontrolle von macOS für geschützte Orte.

- **Ohne Sandbox bleiben** (wie die Vorlage, kein App Store). Damit braucht
  es keine security-scoped Bookmarks, und gemerkte Ordner werden als Pfade
  gespeichert.
- **macOS fragt einmal pro geschütztem Bereich:** Schreibtisch, Dokumente,
  Downloads, iCloud Drive, Wechseldatenträger, Netzlaufwerke.
  - Dafür kommen die Texte `NSDesktopFolderUsageDescription`,
    `NSDocumentsFolderUsageDescription`, `NSDownloadsFolderUsageDescription`,
    `NSRemovableVolumesUsageDescription` und
    `NSNetworkVolumesUsageDescription` in `Info.plist`, auf Deutsch und
    Englisch über `InfoPlist.strings`.
  - Vollzugriff auf die Festplatte ist nicht nötig, Lichtkasten fragt nie
    danach.
- **Abgelehnt:** Es kommt ein leerer Zustand mit Erklärung und einem Button
  zu „Datenschutz › Dateien und Ordner“.
- **Die Freigaben hängen an der Signatur.** Mit Ad-hoc-Signatur fragt macOS
  nach jedem Update neu, mit dem Zertifikat „Apple Development“ nicht. Das
  Zertifikat ist für Lichtkasten deshalb vor dem ersten Release Pflicht
  ([einrichtung.md](../einrichtung.md), Abschnitt 5). Der Dev-Build hat
  eigene Freigaben.
- **Zu prüfen in #3:** Zählt ein Ordner, der über den Öffnen-Dialog oder per
  Drag-and-drop gewählt wurde, als Zustimmung, sodass keine Rückfrage kommt?

### 6. Öffnen von außen

- **Dokumenttypen:** `CFBundleDocumentTypes` für `public.image`,
  `public.movie` und `public.folder` mit `LSHandlerRank = Alternate`. So
  steht Lichtkasten unter „Öffnen mit“ und nimmt Drops aufs Dock-Symbol an,
  ohne sich zum Standardprogramm zu machen.
- **Aufrufe annehmen:** `RunEvent::Opened` und die Argumente beim Start
  werden ausgewertet. `tauri-plugin-single-instance` leitet einen zweiten
  Aufruf ins laufende Fenster.
- **Kommandozeile:** `open -a Lichtkasten <pfad>` geht ohne Weiteres. Ein
  Befehl `lichtkasten <pfad>` kommt über ein `binary`-Stanza im Cask.

## Tickets

Reihenfolge innerhalb einer Stufe wie aufgeführt.

### prio-a

- #2 Menü heißt „Datei“ statt „Ablage“
- #3 Ordner über Datei › Ordner öffnen …
- #4 Ordner oder Bild per Drag-and-drop öffnen
- #5 „Öffnen mit“ im Finder und von der Kommandozeile
- #6 Raster mit Vorschaubildern
- #7 Einzelansicht
- #8 EXIF-Daten in der Einzelansicht einblenden
- #9 Ordnerstruktur des geöffneten Ordners in der Seitenleiste
- #10 Seitenleiste mit zuletzt geöffneten und gemerkten Ordnern
- #11 Ordner überwachen
- #12 Sterne in XMP-Begleitdateien

### prio-b

Gemeinsamer Plan: [ordnen-bearbeiten.md](ordnen-bearbeiten.md).

- #13 Sortieren nach Name, Aufnahmedatum oder Größe
- #14 Unterordner im Raster einbeziehen
- #15 Videos in der Einzelansicht abspielen
- #16 Tags vergeben und entfernen
- #17 Suchleiste filtert beim Tippen
- #18 Ablage am unteren Rand
- #19 Alben (virtuell)
- #20 Bearbeitung: Grundlage, Drehen, Zuschneiden, Gerade richten
- #21 Bearbeitung: Licht und Farbe
- #22 Bearbeitung: Schwarzweiß, Sepia, Schärfen
- #23 Rote Augen entfernen
- #24 Als Kopie speichern
- #25 Exportieren in wählbarer Größe und Qualität
- #26 Diashow im Vollbild
- #27 Umbenennen und Verschieben
- #36 Fotos in den Papierkorb legen (aus #27 abgespalten)
- #37 Mehrere Fotos im Raster auswählen

### prio-c

Gemeinsamer Plan: [zeitleiste-karte-personen.md](zeitleiste-karte-personen.md).

- #28 Gesichter erkennen, nur auf dem Gerät
- #29 Fotos mit GPS-Daten auf einer Karte
- #30 Collage
- #31 Zeitleiste über die gemerkten Ordner

### später

- #32 Schattenablage für schreibgeschützte Ordner
- #33 Backend für Windows und Linux

## Offene Fragen

1. ~~**Ablage nach Neustart**~~ – entschieden: Die Ablage übersteht einen
   Neustart. Gespeichert wird nur die Liste der Pfade im Store; das ist kein
   Bilddatum und bricht das Grundprinzip nicht. Verschobene oder gelöschte
   Bilder erscheinen als „nicht gefunden“ (#18).
2. ~~**Kartenquelle (#29)**~~ – entschieden: [OpenFreeMap](https://openfreemap.org)
   (kostenlos, ohne Registrierung und API-Schlüssel, Daten von
   OpenStreetMap), angezeigt mit MapLibre GL JS (BSD-3-Clause).
   - Nicht `tile.openstreetmap.org`: Dessen Nutzungsregeln verlangen für
     verbreitete Apps eine vorherige Genehmigung und erlauben Sperren ohne
     Vorwarnung.
   - Datenschutz: Kacheln werden erst geladen, wenn du die Karte öffnest, nie
     im Hintergrund. Der Server sieht IP-Adresse und Kartenausschnitt, nicht
     die Fotos oder ihre Koordinaten. Beim ersten Öffnen sagt ein Satz, was
     gesendet wird; die README nennt den Dienst unter „Privacy“.
   - Kein Verlass auf Verfügbarkeit: Die Adresse des Kartenstils steht an
     einer Stelle, damit sie sich wechseln lässt (auch zu einer eigenen
     Instanz). Ist der Dienst nicht erreichbar, zeigt die Karte das in Worten
     und die Fotos bleiben als Liste nach Orten erreichbar.
3. ~~**Sidecar-Name**~~ – entschieden: Lichtkasten schreibt `bild.jpg.xmp`
   (eindeutig) und liest zusätzlich `bild.xmp` (Lightroom, Capture One), in
   die es nie schreibt (#12).
4. ~~**Vorlage**~~ – erledigt: „Ablage“ → „Datei“ ist auch in
   `ma6/tauri-mac-template` korrigiert (ma6/tauri-mac-template#1).
