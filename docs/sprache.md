# Sprache und Texte

Alle Texte der App (Oberfläche, Menü, Fehlermeldungen, Dateien, die sie schreibt) folgen dem
[Writing-Guide von Dessau](https://dessau.ma6.me/libs/dessau/reference/writing.html).
Diese Datei fasst die Regeln für dieses Projekt zusammen und legt fest, was
Dessau dem Produkt überlässt (Ebene 3: Produkt-Stimme).

Die Texte liegen in [`src/lib/i18n/de.json`](../src/lib/i18n/de.json) und
[`src/lib/i18n/en.json`](../src/lib/i18n/en.json). Die Texte des nativen Menüs
stehen in [`src-tauri/src/menu.rs`](../src-tauri/src/menu.rs).

Die Projektdoku in `docs/` ist deutsch. Ausnahme ist die
[`README.md`](../README.md): Sie ist englisch, weil sie die einzige Info für
Nutzende ist. Sie nutzt die englischen Begriffe aus dem Glossar und
`en.json` genau so, wie sie in der App stehen.

## Produkt-Stimme (Festlegungen für dieses Projekt)

- **Anrede:** „Du“, kollegial. Auf Englisch knapp und direkt mit „you“.
  Die Anrede wird nie gemischt.
- **Zielgruppe:** Menschen, die Fotos als Hobby machen. Alltagswörter statt
  Fachsprache der Bildbearbeitung („Aufhellen“, nicht „Belichtungskorrektur
  +EV“); unvermeidliche Fachbegriffe wie EXIF oder RAW beim ersten Auftreten
  erklären.
- **Ton:** ruhig und sachlich. Keine Ausrufezeichen, keine Alarmwörter,
  kein „leider“, keine Schuldzuweisung.
- **Sprachen:** Deutsch und Englisch. Jeder Text existiert in beiden
  Dateien, ein Test prüft das.
- **Englisch ist britisch:** -ise (recognise, minimise), colour, licence
  als Nomen, license als Verb. Das gilt für App, Menü, README und
  Release-Notizen. Ausnahme sind maschinenlesbare Kennungen in Dateiformaten.

## Regeln aus Dessau, kurz

1. Klar statt originell: ein Gedanke pro Satz, aktiv, konkret.
2. Nur so viel Text, wie die Entscheidung braucht.
3. Ein Begriff pro Konzept (siehe Glossar unten), keine Synonyme zur
   Abwechslung.
4. Beschreiben, was die Person tut oder erlebt, nicht was das System tut.
   „Deine Datei ist gespeichert“, nicht „Das System hat … persistiert“.
5. Sagen, was als Nächstes zu tun ist, besonders bei Fehlern und leeren
   Zuständen.
6. Keine Großbuchstaben als Gestaltungsmittel.
7. Geschlechtergerecht: neutrale Begriffe („Nutzende“, „wer eine Datei
   öffnet …“). Kein generisches Maskulinum.
   Gendersternchen nur als Notlösung. Englisch: singular „they“.

## Elemente

| Element | Regel | Beispiel |
|---|---|---|
| Button | Verb, das die Handlung nennt. Kein „OK“, „Ja“, „Bestätigen“. | „Datei speichern“ |
| Button mit Folgeschritt | endet mit „…“ | „Einstellungen …“, „Datei auswählen …“ |
| Auslassungspunkte | Deutsch: vor „…“ steht ein schmales geschütztes Leerzeichen (U+202F), nie ein normales: Abstand wie im Duden, aber kein Umbruch davor. Englisch: „…“ direkt am Wort, nur nach einem Doppelpunkt als Platzhalter mit Leerzeichen („Name: …“). Tests in `i18n.test.ts` und in `menu.rs` prüfen das. | „Öffnen …“ / „Open…“ |
| Großschreibung, Englisch | Title Case (Chicago, wie Apple) für Menüpunkte, Buttons, Einträge in Kontextmenüs, Fenstertitel und Titel eigener Dialoge: kleine Wörter (a, an, the, and, or, to, of, in, on, for, as, at, by, from, with) klein, außer am Anfang. Satzschreibung für Fragen und Sätze in Rückfragen, Überschriften im Inhalt, Beschriftungen, Optionen, Hinweise, Status und Fließtext. Zugängliche Namen folgen dem sichtbaren Text. | „Check Now“, „Show Third-Party Licences“ / „Colour scheme“, „Checking for updates…“ |
| Umbruch in Buttons | Beschriftungen brechen nie um (`white-space: nowrap` in `base.css`); wird es eng, bricht die Reihe der Buttons als Ganzes um | |
| Beschriftung | Nomen, keine Frage, nie nur Platzhalter | „Farbschema“ |
| Pflichtfeld | in Worten markieren: „(erforderlich)“ | |
| Hinweis | Regel oder Format vorher nennen, nicht die Beschriftung wiederholen | „„System“ folgt der Einstellung deines Betriebssystems.“ |
| Fehler | erst was nicht geht, dann was zu tun ist; sagen, ob Eingaben erhalten bleiben | „Lichtkasten konnte nicht nach Updates suchen. Prüf deine Internetverbindung und versuch es noch einmal.“ |
| Laden | sagen, was passiert, und in der Live-Region ansagen (`announce()`) | „Suche nach Updates …“ |
| Leerer Zustand | Zweck erklären und erste Handlung anbieten | |
| Löschen | kein „Sind Sie sicher?“; Umfang und Folge nennen; Abbrechen sagt, was stattdessen passiert | „Eintrag löschen“ / „Eintrag behalten“ |
| Erfolg | bestätigen, was passiert ist und wo das Ergebnis liegt | „Gespeichert in Dokumente/Bericht.md“ |

## Zahlen, Zeiten, Größen

Immer über [`src/lib/format.ts`](../src/lib/format.ts), nie von Hand:

- Zahlen und Prozente mit den Trennzeichen der Sprache.
- Zwischen Zahl und Einheit steht ein schmales geschütztes Leerzeichen
  (U+202F). Nicht „aufräumen“.
- 24-Stunden-Zeit in beiden Sprachen.
- In Dateien, die Maschinen lesen, stehen maschinenlesbare Werte
  (ISO-Datum, Anteil als Bruch), nicht formatierte.

## Barrierefreiheit in Texten

- Linktext sagt, wohin der Link führt. Nie „hier klicken“.
- Der zugängliche Name enthält die sichtbare Beschriftung.
- Steuerelemente nur mit Symbol brauchen einen zugänglichen Namen.
- Jeder Status hat ein Wort, nie nur eine Farbe oder einen Punkt.
- Keine Verweise auf Positionen („der Kasten rechts“).
- Fachbegriffe beim ersten Auftreten erklären.

## Beispieldaten

Erfundene Namen mit Umlauten und Sonderzeichen, etwa „Søren Kühn“ oder
„Łucja Wiśniewska“. Nie echte Personen, auch nicht in Tests, Screenshots oder
Commit-Nachrichten. Kein Lorem ipsum.

## Glossar

Ein Begriff pro Konzept. Neue Begriffe hier eintragen, bevor sie in der App
auftauchen.

| Deutsch | Englisch | Bedeutung |
|---|---|---|
| Lichtkasten | Lichtkasten | Name der App, in allen Sprachen gleich, wird nicht übersetzt |
| Einstellungen | Settings | eigenes Fenster, ⌘, |
| Darstellung | appearance | Bereich der Einstellungen (Farbschema, Sprache); Menü „Darstellung“ |
| Farbschema | colour scheme | System, Hell oder Dunkel |
| Sprache der Oberfläche | interface language | die Sprache der App selbst; Standard „System“ |
| Update | update | eine neue Version der App, die sie selbst lädt und installiert |
| Nach Updates suchen | check for updates | bei GitHub nach einer neuen Version fragen; beim Start oder mit „Jetzt suchen“ |
| Updates automatisch installieren | install updates automatically | im Hintergrund laden, beim Beenden installieren |
| Neuerungen | what’s new | die Release-Notes einer Version auf GitHub |
| Drittlizenzen | third-party licences | Lizenzen aller mitgelieferten Software, im Fenster „Über“ |
| Datei (Menü) | File | Menü mit „Ordner öffnen …“; heißt im heutigen macOS „Datei“, nicht mehr „Ablage“ |
| Ordner | folder | ein Ordner im Finder; Lichtkasten zeigt seine Bilder, ohne sie zu importieren |
| Ordner öffnen … | Open Folder… | Menü „Datei“, ⌘O |
| Zuletzt geöffnet | Open Recent (Menü), Recent (Liste) | bis zu 10 zuletzt geöffnete Ordner, im Menü „Datei“ und in der Seitenleiste |
| Liste leeren | Clear Menu | leert „Zuletzt geöffnet“; die Ordner selbst bleiben unberührt |
| gemerkter Ordner, Ordner merken, Nicht mehr merken | saved folder, Save Folder, Remove from Saved | Ordner, die dauerhaft in der Seitenleiste stehen und überwacht werden |
| Ordnerbaum | folder tree | Unterordner eines Ordners in der Seitenleiste |
| Im Finder zeigen | Show in Finder | Kontextmenü der Seitenleiste |
| Nach oben, Nach unten | Move Up, Move Down | Reihenfolge der gemerkten Ordner |
| Aus der Liste entfernen | Remove from List | nimmt einen Ordner aus „Zuletzt geöffnet“, der Ordner selbst bleibt |
| Raster | grid | Ansicht mit Vorschaubildern |
| Einzelansicht | single view | ein Bild groß, mit ←/→ durch den Ordner |
| Vorschaubild | thumbnail | kleines Bild im Raster |
| Vergrößern, Verkleinern | Zoom In, Zoom Out | Menü „Darstellung“, ⌘+ und ⌘− |
| Weitere Aktionen | More Actions | Knopf „…“ neben dem Zoom über dem Raster (Tooltip und VoiceOver); öffnet die wichtigsten Befehle der Ansicht als Menü |
| Originalgröße | Actual Size | 100 %: ein Bildpixel auf einem Bildschirmpixel, ⌘0 |
| Einpassen | Zoom to Fit (Menü), Fit (Button) | das ganze Foto im Fenster, ⌘9 |
| Informationen einblenden/ausblenden | Show Info, Hide Info | Menü „Darstellung“, ⌘I; Leiste rechts in der Einzelansicht |
| Mit KI erstellt, Mit KI bearbeitet | Made with AI, Edited with AI | Hinweis oben in der Infoleiste, wenn die Datei es sagt; „KI“ bzw. „AI“, nie „künstliche Intelligenz“ ausgeschrieben |
| Aufgenommen, Kamera, Objektiv, Maße, Ort | Taken, Camera, Lens, Dimensions, Location | Angaben in der Leiste; Fachangaben (Blende, Belichtungszeit, ISO, Brennweite) unter „Details“ |
| Im Finder zeigen | Show in Finder | Kontextmenü; markiert Fotos oder Ordner im Finder |
| Mit Standardprogramm öffnen | Open with Default App | Kontextmenü; das Programm, das macOS für den Dateityp nimmt |
| Pfad kopieren, Pfade kopieren | Copy Path, Copy Paths | Kontextmenü; ein Pfad pro Zeile |
| Kopieren (Fotos) | Copy | Kontextmenü und Menü „Bearbeiten“, ⌘C; Fotos in die Zwischenablage |
| Teilen, Teilen … | Share, Share… | Knopf und Kontextmenü; öffnet das Teilen-Menü von macOS |
| Auf Instagram posten … | Post on Instagram… | Kontextmenü für ein Foto; öffnet die Website, gepostet wird dort |
| Freigabelink kopieren | Copy Share Link | Kontextmenü für Fotos und Ordner in einem Nextcloud-Ordner; „Freigabelink“ wie in Nextcloud, nie „Share-Link“ |
| Drehen, Datei (Kontextmenü) | Rotate, File | Untermenüs im Kontextmenü eines Fotos: „Nach rechts drehen“, „Nach links drehen“ bzw. „Im Finder zeigen“, „Mit Standardprogramm öffnen“, „Pfad kopieren“ |
| Zurück zur Übersicht | Back to Overview | Kontextmenü der Einzelansicht; der Button heißt kurz „Zurück“ |
| Unterordner aufklappen, zuklappen | Expand Subfolders, Collapse Subfolders | Kontextmenü der Seitenleiste |
| Größer, Kleiner, Standardgröße | Larger, Smaller, Default Size | Kontextmenü im Raster, für die Vorschaubilder |
| In den Papierkorb legen | Move to Trash | Menü „Datei“, ⌘⌫; nie „löschen“ im Menü, denn endgültig gelöscht wird nichts |
| Einsortieren, Ordner einsortieren … | Sort In, Sort In Folder… | „Einsortieren“ heißt auch das Untermenü im Menü Datei mit den drei Befehlen; Fotos und Videos aus einem Ordner (Speicherkarte) nach Aufnahmedatum in den Zielordner kopieren; nie „Importieren“, denn es gibt keine Bibliothek |
| Ordner einsortieren nach … | Sort In Folder To… | wie „Ordner einsortieren …“, fragt aber auch nach dem Zielordner; nur für diesen einen Lauf |
| Diesen Ordner einsortieren … | Sort In This Folder… | wie „Ordner einsortieren …“ für den Ordner, der gerade offen ist, ohne Ordnerwahl; im Menü Datei › Einsortieren, im Kontextmenü des Rasters und im „…“-Knopf; nicht bei Alben und Übersichten |
| Trotzdem einsortieren | Sort In Anyway | übernimmt Fotos, die schon einmal einsortiert und im Zielordner gelöscht waren |
| Vergessen … (schon einsortierte Fotos) | Forget… | Lichtkasten vergisst, was schon einsortiert war; gelöschte Fotos kommen beim nächsten Mal wieder |
| Neue Fotos automatisch einsortieren | Sort in new photos automatically | Switch unter Einstellungen › Einsortieren; überwacht die Ordner der Liste, solange Lichtkasten läuft |
| Im Hintergrund einsortieren | Sort in with the window closed (Menü: Sort In with Window Closed) | Switch darunter und im Menü am Symbol in der Menüleiste (#119); „Menüleiste“ heißt der Streifen oben am Bildschirm, nicht „Tray“, denn das ist die Ablage |
| Im Hintergrund weiterlaufen / Ganz beenden | Keep Running / Quit Completely | Antworten auf die Frage bei ⌘Q (#125); „Immer im Hintergrund weiterlaufen“ (Always keep running in the background), in den Einstellungen „Bei ⌘Q immer weiterlaufen“ (Always keep running after ⌘Q) |
| Zielordner | target folder | wohin beim Einsortieren kopiert wird, gewählt unter Einstellungen › Einsortieren |
| Originale danach: Behalten / In den Papierkorb legen | Originals afterwards: Keep / Move to Trash | was nach dem Einsortieren mit den Originalen geschieht; Standard ist Behalten |
| Umbenennen … | Rename… | Menü „Datei“ und Kontextmenü; Feld unter dem Vorschaubild, die Endung bleibt |
| Verschieben nach … | Move To… | Menü „Datei“ und Kontextmenü; oder Fotos auf einen Ordner der Seitenleiste ziehen; überschreibt nie |
| Widerrufen | Undo | Menü „Bearbeiten“, ⌘Z; holt auch ein Foto aus dem Papierkorb zurück |
| Sterne | rating | Bewertung mit 0 bis 5 Sternen; im Englischen sichtbar als „stars“; Tasten 0–5, „3 Sterne“, „1 Stern“, „keine Sterne“ |
| nicht gespeichert | not saved | Sterne, die sich nicht schreiben ließen; Hinweis mit „Erneut versuchen“ (Try Again) und „Verwerfen“ (Discard) |
| Tag | tag | Stichwort an einem Bild; Feld „Tags“ in der Infoleiste, „Tag hinzufügen“, Kontextmenü „Tags …“; Groß- und Kleinschreibung zählen nicht |
| Bildunterschrift | caption | kurzer Text zu einem Foto; Feld „Bildunterschrift“ in der Infoleiste, steht unter dem Foto und in der Diashow („Bildunterschriften“ blendet sie ein oder aus); nie „Beschreibung“ oder „Titel“ |
| Reihenfolge, Sortieren nach | Order (Auswahl), Sort By (Menü) | Name, Aufnahmedatum oder Größe, auf- oder absteigend; im Aufklappmenü als „Aufnahmedatum (neueste zuerst)“ usw. |
| Aufnahmedatum | date taken | wann das Foto aufgenommen wurde, laut Kamera; fehlt es, zählt die letzte Änderung der Datei |
| Suchen, Suche löschen | Find (Menü), Search (Feld), Clear Search | Menü „Bearbeiten“, ⌘F; sucht im Namen, in Tags, Personen, der Bildunterschrift und im Datum (2019, 2019-07, 2019-07-14) |
| Mit Unterordnern | Include subfolders | Checkbox über dem Raster: zeigt auch die Fotos aller Unterordner, mit einer Überschrift je Ordner |
| Ordnerdatei | folder file | versteckte Datei `.lichtkasten` mit Einstellungen des Ordners (Reihenfolge); nie Bilddaten |
| Album | album | virtuelle Sammlung, verweist auf Dateien, kopiert nichts; „Neues Album“, „Zum Album hinzufügen“, „Aus dem Album entfernen“, „Album auflösen …“ (Dissolve Album…, nie „löschen“: die Fotos bleiben) |
| Ablage | tray | Leiste am unteren Rand zum Sammeln von Bildern aus verschiedenen Ordnern; „In die Ablage“ (Add to Tray, Taste A), „Ablage leeren“ (Clear Tray), „nicht gefunden“ (not found) |
| Bearbeitung | edit | nicht destruktive Änderung, das Original bleibt unverändert |
| Foto bearbeiten | Edit Photo (Menü „Bild“, Kontextmenü), Edit (Button) | öffnet die Bearbeiten-Ansicht, ⌘E; „Fertig“ (Done) sichert, „Abbrechen“ (Cancel) verwirft |
| Bild (Menü) | Image | Menü mit „Foto bearbeiten“, Drehen und „Auf Original zurücksetzen“ |
| Nach rechts drehen, Nach links drehen | Rotate Clockwise, Rotate Anticlockwise | Vierteldrehung, ⌘R und ⌥⌘R; im Button kurz „Rechts“, „Links“ (Right, Left) |
| Zuschneiden | Crop | Ausschnitt wählen; Rahmen mit Griffen |
| Format (Zuschneiden) | Format | Seitenverhältnis als Buttons, kurze Namen, Verhältnis darunter: Allgemein (Frei, Original, Quadrat, 4:3, 3:2, 16:9; Ausrichtung Quer oder Hoch), Soziale Netze (Hochkant 4:5, Quer 1,91:1, Story 9:16), Film (Cinemascope 2,39:1); engl. General, Social Networks, Film; Freeform, Portrait, Landscape, Story, Cinemascope. Keine Markennamen in der App |
| Gerade richten | Straighten | schiefes Foto bis 45° drehen; zoomt so weit, dass keine leeren Ecken bleiben |
| Auf Original zurücksetzen | Revert to Original | nimmt alle Bearbeitungen eines Fotos zurück; ⌘Z holt sie wieder |
| Automatisch verbessern | Auto Enhance | ein Klick für Helligkeit, Kontrast und Farbe (Core Image) |
| Helligkeit, Lichter, Schatten, Kontrast, Sättigung, Wärme | Brightness, Highlights, Shadows, Contrast, Saturation, Warmth | Regler unter „Licht und Farbe“ (Light and colour), −100 bis +100, Doppelklick setzt zurück |
| Schwarzweiß, Sepia, Schärfen | Black and white, Sepia, Sharpen | unter „Effekte“ (Effects); Sepia und Schärfen als Regler 0 bis 100 |
| Rote Augen | red eye | „Automatisch korrigieren“ (Fix automatically), „Von Hand korrigieren“ (Fix by Hand): Klick aufs Auge setzt einen Kreis |
| bearbeitet | edited | kleiner Stift oben im Vorschaubild |
| Original | original | die Bilddatei, wie sie im Ordner liegt |
| Als Kopie speichern … | Save as Copy… | bearbeitetes Bild als neue Datei, ⇧⌘S; Sichern-Dialog mit Vorschlag „bild (bearbeitet).jpg“ bzw. „image (edited).jpg“ neben dem Original, sonst mit Zahl; ersetzt nie eine Datei |
| Collage | Collage | „Collage …“ im Kontextmenü, „Collage“ in der Ablage; „Anordnung“ (Layout) mit „Raster“, „Nebeneinander“, „Untereinander“, „Groß links“, „Groß oben“, „Mosaik“; „Abstand“ (Spacing), „Hintergrund“ (Background), „Sichern …“ (Save…) |
| Exportieren | Export | Bilder als neue Dateien in wählbarer Größe und Qualität, „Exportieren …“ ⇧⌘E; „Zielordner“ (Destination folder), „Ort entfernen“ (Remove location), „Lange Kante“ (Long edge) |
| Drucken | Print | „Drucken …“ ⌘P; „Aufteilung“ (Layout) mit „Ganze Seite“, „2 pro Seite“, „4 pro Seite“, „Kontaktbogen“ (Contact Sheet: kleine Fotos mit Dateinamen); „Ausrichtung“ (Orientation) mit „Hochformat“/„Querformat“; „Ränder“ (Margins) |
| Kürzen | Trim | Video kürzen: „Video kürzen …“ ⌘T, Schere in der Leiste; „Anfang“/„Ende“ (Start/End), „Vorschau“ (Preview), „Als Kopie sichern …“ (Save as Copy…); Kopie heißt „Name (gekürzt)“ / „name (trimmed)“ |
| Fotoordner | photo folders | Ordner, deren Fotos samt Unterordnern Zeitleiste, Karte und Personen zeigen; Einstellungen › „Fotoordner“ (Photo Folders), „Ordner hinzufügen …“ (Add Folder…), „Zu den Fotoordnern hinzufügen“ (Add to Photo Folders); nicht mit „gemerkter Ordner“ vermischen |
| Ort | place | Ortsname zu einem Foto mit GPS-Daten, „Lissabon, Distrikt Lissabon, Portugal“; in den Infos in der Zeile „Ort“ |
| Live-Foto | Live Photo | bewegtes Foto: iPhone-Paar aus Foto und MOV oder Motion Photo (Video im JPEG); Symbol mit Ringen, Knopf „Live-Foto ▶“ in der Ecke des Fotos, Tooltip „Bewegung abspielen (L)“ (Play the motion); Fachwort „Motion Photo“ nur in der README |
| An diesem Tag | On This Day | eigener Eintrag in der Seitenleiste neben „Zeitleiste“: Fotos vom heutigen Tag früherer Jahre; Überschrift je Jahr „vor 3 Jahren · 2023“ (3 years ago · 2023); Switch „Genau“ (Exact) oder „± 3 Tage“ (± 3 Days), nie „unscharf“ oder „fuzzy“; Kalender „Tag wählen“ (Choose a Day) mit „Heute“ (Today), „dieses Jahr · 2026“ (This year · 2026) |
| Zeitleiste | Timeline | alle Fotos der Fotoordner nach Monaten, im Abschnitt „Übersicht“ (Overview) der Seitenleiste; „Ohne Datum“ (No Date), „Im Ordner zeigen“ (Show in Folder) |
| Karte | Map | Fotos mit Ort auf der Karte; ihre Anordnung „Streifen“ (Strip) oder „Raster“ (Grid); „Karte laden“ (Load Map) als Zustimmung, „‹ Zurück zur Karte“ (‹ Back to Map); Einstellungen › „Datenschutz“ (Privacy); „kleine Karte“ (small map) in den Infos, „Auf der großen Karte zeigen“ (Show on the Big Map) |
| Personen | People | Gesichter in den Fotoordnern; „Gesichter erkennen“ (Recognise Faces), „Unbenannte Person“ (Unnamed Person), „Namen geben …“ (Add Name…), „Nicht diese Person“ (Not This Person), „{n} Personen zusammenlegen …“ (Merge {n} People…), „Ist das auch {Name}? …“ (Is This Also {name}?…), „Vorschläge“ (suggestions), „Ja“/„Nein“ (Yes/No); nie „Gesichtserkennung wie Apple Fotos“ versprechen |
| Aufräumen | Tidy Up | Ansicht „Aufräumen …“ im Menü Darstellung: „Ähnliche Aufnahmen“ (Similar Shots), „Unscharf oder misslungen“ (Blurry or Failed), „Behalten“/„Löschen“ (Keep/Delete), „Vorschlag“ (Suggestion), Gründe „am schärfsten“, „am besten belichtet“, „Gesichter am besten getroffen“, „hat die meisten Sterne“, „insgesamt am gelungensten“; Mängel „unscharf“, „viel zu dunkel“, „viel zu hell“ |
| Diashow | slideshow | Bilder nacheinander im Vollbild, ⌥⌘P; „Anhalten“, „Weiter abspielen“, „Beenden“ (Pause, Resume, End), „Dauer je Foto“ (Time per photo) |
| Begleitdatei | sidecar file | `bild.jpg.xmp` neben dem Bild mit Sternen, Tags, Bearbeitungen und Alben |
| schreibgeschützt | read-only | Ordner, in den Lichtkasten nicht schreiben darf; ansehen geht, ordnen nicht |
