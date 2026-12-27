# Lichtkasten

Desktop-App (Tauri 2 + Svelte 5 + Rust). Fokus macOS (Apple Silicon);
Windows und Linux sind vorgesehen.

Lichtkasten ist ein schneller Bildbetrachter mit leichter Fotoverwaltung, der
direkt mit den Bilddateien in ihren Ordnern arbeitet: ansehen, mit Sternen,
Tags und virtuellen Alben ordnen, nicht destruktiv bearbeiten, exportieren
und als Diashow zeigen. Vorbild ist das alte Picasa im Ansatz, nicht im
Aussehen: kein Nachbau von Namen, Logo oder Oberfläche.

Nicht Teil der App: eigene Bibliothek, Cloud, Sync,
Konto, Hochladen zu Diensten, Anbindung an soziale Netze, RAW-Entwicklung für
Profis, Zugriff auf die Mediathek von Apple Fotos.

Erlaubt ist das Übergeben: Lichtkasten legt eine Kopie in die Zwischenablage
(#115), reicht sie an das Teilen-Menü von macOS weiter (#116) oder öffnet die
Website, auf die man das Foto selbst zieht (Instagram, #118). Senden und
Anmelden ist Sache des anderen Programms, Lichtkasten lädt selbst nichts hoch.
Einzige Anmeldung ist die freiwillige an der eigenen Nextcloud, nur für
Freigabelinks auf Dateien, die der Nextcloud-Client schon synchronisiert (#117).
Plan: [docs/plaene/weitergeben.md](docs/plaene/weitergeben.md).

**Zielgruppe: Menschen, die Fotos als Hobby machen und sammeln, bewusst kein
Profi-Werkzeug.** Maßstab für Umfang und Tiefe ist Apple Fotos, nicht
Lightroom: Was dort ein Handgriff ist, soll es hier auch sein, und was es
nur in Lightroom gibt, gehört in der Regel nicht hierher. Daraus folgt für
jede Funktion:

- Gute Voreinstellungen statt vieler Optionen. Eine neue Einstellung braucht
  einen Grund, den eine Hobby-Fotografin oder ein Hobby-Fotograf nachvollzieht.
- Ein Handgriff für das Übliche (ein Klick auf „Automatischer Kontrast“
  statt Gradationskurve). Regler nur, wo sie im Alltag gebraucht werden.
- Alltagswörter statt Fachsprache der Bildbearbeitung. Unvermeidliche
  Fachbegriffe (EXIF, RAW) werden beim ersten Auftreten erklärt.
- Nicht dazu gehören: Gradationskurven, Ebenen, Masken, Farbmanagement-
  Optionen, Stapelverarbeitung mit Regeln, Metadaten-Editor, Workflows für
  Kundenaufträge. Solche Wünsche bekommen das Label `später` oder werden
  abgelehnt.

## Grundprinzip (verbindlich, geht jeder Funktion vor)

1. **Die Dateien bleiben, wo sie sind.** Keine Bibliothek, kein Import, kein
   Kopieren oder Verschieben in einen App-Ordner. Die Ordner im Finder sind
   die Struktur.
2. **Jeder Ordner lässt sich öffnen:** Datei › Ordner öffnen,
   Drag-and-drop auf Fenster oder Dock-Symbol, „Öffnen mit“ im Finder,
   Kommandozeile. Ein einzelnes Bild öffnet die Einzelansicht mit seinen
   Nachbarn im Ordner.
3. **Was in der App gesetzt wird (Sterne, Tags, Bearbeitungen, Alben),
   liegt als Begleitdatei neben den Bildern im selben Ordner,** damit es
   Verschieben, Kopieren und andere Platten übersteht. Das Format legt der
   Plan [docs/plaene/grundlagen.md](docs/plaene/grundlagen.md) fest.
4. **Die App hält höchstens einen Cache** (Vorschaubilder, Suchindex) unter
   `~/Library/Caches/com.martin-gude.lichtkasten`. Er ist jederzeit löschbar,
   wird neu aufgebaut und ist nie die Quelle der Wahrheit. Nichts, was nur im
   Cache steht, darf verloren gehen, wenn er gelöscht wird.
5. **Originaldateien werden nie verändert.** Kein Schreiben in Bilddateien,
   auch nicht in deren Metadaten. Verschieben, Umbenennen und Löschen nur auf
   ausdrücklichen Befehl, Löschen nur in den Papierkorb. Neue Bilddateien
   entstehen nur durch „Exportieren“, „Als Kopie speichern“, „Einsortieren“
   oder „Kopieren“ (⌥-Ziehen auf einen Ordner, mit Begleitdaten, #74), nie
   anstelle eines Originals und nie über eine vorhandene Datei.
   Herausziehen aus dem Fenster gilt als Export: Der Finder bekommt nur eine
   Kopie, bearbeitete Fotos werden im Cache gerechnet (#72).

**Einsortieren (Ausnahme zu 1 und 5, #59, #60):** Fotos und Videos aus einem
Quellordner (Speicherkarte, Downloads) werden in einen selbst gewählten
Zielordner *kopiert*, nach Datum abgelegt und neu benannt, von Hand oder für
überwachte Ordner automatisch. Keine Bibliothek, kein App-Ordner, nie
überschreiben. Originale gehen nur in den Papierkorb, wenn das in den
Einstellungen eingeschaltet ist (Standard: aus); das Einschalten ist der
ausdrückliche Befehl. Auch dann erst, nachdem die Kopie geprüft ist, und nie
endgültig. Plan: [docs/plaene/einsortieren.md](docs/plaene/einsortieren.md).

Eine Änderung, die gegen diese Regeln verstößt, wird nicht gebaut, auch
nicht „vorübergehend“; im Zweifel nachfragen.

- Einrichtung aus der Vorlage (einmalig): [docs/einrichtung.md](docs/einrichtung.md)
- Setup, Befehle, Aufbau: [docs/entwicklung.md](docs/entwicklung.md)
- `.dmg` bauen, Signatur, Updates, Release, Homebrew: [docs/build.md](docs/build.md)
- Alle Texte (UI, Menü, Fehlermeldungen): [docs/sprache.md](docs/sprache.md), Anrede „Du“
- Pläne größerer Vorhaben: `docs/plaene/<thema>.md`, Release-Notes: `docs/releases/X.Y.Z.md`
- `README.md` ist englisch und die einzige Info für Nutzende (keine Website):
  bei Änderungen an Bedienung, Formaten oder Datenschutz mitziehen
- Styles: nur semantische Variablen aus `src/lib/styles/tokens.css`, Plattform-
  Werte in `src/lib/styles/platform/<os>.css`, hell und dunkel immer beide
- Lizenz MIT: neue Abhängigkeiten müssen `scripts/check-licenses.sh` bestehen,
  danach `scripts/make-notices.sh`
- App zum Testen immer mit `scripts/dev.sh` starten (heißt dann „Lichtkasten (dev)“).
  Den Dev-Build über seinen Pfad (`target/debug/lichtkasten`) beenden, nie über den
  Namen: `pgrep -x lichtkasten` trifft auch die installierte App.
- Während `scripts/release.sh` läuft, keine Prozesslisten mit Umgebung oder
  vollen Argumenten (`pgrep -fl`, `ps eww`): Sie zeigen den Update-Schlüssel.
  Fortschritt nur über das Log.
- Notarisierung nicht vorschlagen: kein bezahltes Apple-Developer-Programm.
  Signiert wird mit dem kostenlosen „Apple Development“-Zertifikat.

## Arbeitsweise

Verbindlich für jede Änderung in diesem Projekt:

@docs/workflow.md
