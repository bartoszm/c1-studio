# C1 Studio: szybka przeglądarka i indekser katalogu Capture One (plan wstępny)

## Kontekst
Capture One na Windows nie ma API do skryptów. Jego katalog (`C:\c1_catalogs\fuji\fiuji.cocatalogdb`, ~700 MB, 99 tys. zdjęć) to baza SQLite. W WSL istnieje już `c1cat` (`~/capture_one_playground`): narzędzie w Pythonie z ~1 tys. linii przetestowanej wiedzy o schemacie tej bazy. Ta wiedza obejmuje lokalną kopię katalogu z indeksem (pełnotekstowym i geograficznym), wspólną składnię filtrów, bezpieczny zapis (backup, transakcja, blokada, gdy C1 jest otwarty), drzewo słów kluczowych, albumy, trzy poziomy obrazów (miniatura, podgląd, oryginał) i analizę przez Gemini (agy).

Cel: aplikacja desktopowa z interfejsem podobnym do C1. Ma dawać szybki podgląd i wyszukiwanie, gwiazdki, kolory, słowa kluczowe i kategorie, synchronizację z bazą C1 w obie strony, opisy i słowa kluczowe generowane przez AI oraz lokalną analizę zdjęć (dominujące kolory, główny motyw, orientacja, EXIF, ostrość, ekspozycja).

## Decyzje
**Platforma: tylko Windows, natywnie.** Uzasadnienie:
- Capture One, katalog (C:) i zdjęcia (H:) są na Windows.
- Z WSL odczyt `/mnt/c` jest ok. 5 razy wolniejszy; skan katalogu trwa tam 30 s.
- Wykrywanie działającego C1 (procesy, blokady plików) jest natywne dla Windows.

Rdzeń w Pythonie zostaje wieloplatformowy (`pathlib`, bez `fcntl`), więc CLI i plugin dalej działają w WSL.

**Bez Dockera.** Na Windows Docker działa w maszynie wirtualnej Linuksa, więc ma ten sam wolny dostęp do C: i H: co WSL. Nie ma też natywnego GUI ani dostępu do procesów Windows. Dystrybucja: instalator (MSI/NSIS).

**Środowisko deweloperskie: tutaj, na Windows** (`C:\projects\c1-studio`). Z WSL zostaje tylko `agy`, wywoływany przez `wsl.exe`, chyba że zainstalujesz wersję na Windows. Testy na fikstura schematu działają na obu systemach.

**Stos: całość w Rust (Tauri 2), tylko interfejs w Svelte/TS.**

Odpowiednik każdego elementu, który dziś jest w Pythonie:

| Potrzeba | Crate |
|---|---|
| indeks i wyszukiwanie (nie-SQL) | `tantivy` (+ `rstar`, opcjonalnie `roaring`) |
| magazyn danych aplikacji (klucz–wartość) | `redb` + `serde`/`postcard` |
| tylko synchronizacja z katalogiem C1 | `rusqlite` (bundled) |
| obrazy, JPEG-XL, EXIF | `image`, `jxl-oxide`, `kamadak-exif` |
| analiza (k-means, laplasjan, hash percepcyjny) | `ndarray`/`imageproc`, `image_hasher` |
| równoległość | `rayon`, `tokio` |

AI nie jest trudniejsze niż w Pythonie:
- **Claude API:** nie ma oficjalnego SDK dla Rusta, ale Messages API to prosty JSON (`reqwest` + `serde`). Ustrukturyzowaną odpowiedź wymusza narzędzie (tool) z JSON Schema.
- **Gemini przez agy:** wywołanie procesu.
- Opcjonalnie crate `rig` (wspólny interfejs dla Anthropic i Gemini).

Logowanie i ocena promptów: LangChain/LangSmith nie mają SDK dla Rusta, a orkiestracja agentów nie jest tu potrzebna (jedno wywołanie na zdjęcie lub arkusz). Śledzenie wywołań przez OpenTelemetry (`tracing` + `opentelemetry-otlp`). LangSmith i Langfuse przyjmują OTLP, więc LangSmith zostaje do podpięcia później bez zmian w kodzie. Na start: własna tabela `ai_runs` (prompt, model, koszt, odpowiedź, decyzja użytkownika) jako zbiór do ewaluacji.

**Ryzyko przepisania logiki zapisu:** dwa wiersze metadanych, dwie kolejności słów kluczowych, drzewo słów kluczowych (nested set). Ograniczamy je tak:
- Pythonowy `c1cat` zostaje jako **wzorzec (oracle)**. Testy różnicowe wykonują tę samą operację w Pythonie i w Rust na dwóch kopiach katalogu i porównują zrzut tabel `ZKEYWORD` i `ZIMAGEMETADATA`.
- Port idzie od odczytu do zapisu. Zapis jest włączany dopiero po zielonych testach różnicowych.
- Efekt uboczny: CLI `c1cat` w Rust działa natywnie na Windows, więc plugin Claude Code przestaje potrzebować pośrednictwa WSL. Pythonowy `c1cat` zostaje wycofany po zakończeniu portu.

Interfejs: Svelte (TS) w webview Tauri. Wirtualizowana siatka 100 tys. miniatur i ciemny motyw w stylu C1 (CSS); Rust serwuje obrazy przez własny protokół `c1img://` (miniatury `.cot` przekazywane bez dekodowania). Jeśli chcesz mieć 100% Rusta: Leptos (Rust kompilowany do WASM). Kosztem jest mniejszy ekosystem komponentów, dlatego Svelte jest domyślne.

**Repozytorium: monorepo `c1-studio` w `C:\projects` (zatwierdzone).** Python `c1cat` jest przenoszony z historią git (`git subtree add`) do `legacy/`. Jedno źródło prawdy dla rdzenia, CLI, pluginu, aplikacji i testów różnicowych.

Struktura (workspace Cargo):
```
c1-studio/
  crates/c1model/   # model kanoniczny, trait PhotoSource, Change, testy zgodności
  crates/source-c1/ # implementacja dla Capture One: catalog, safety, keywords, collections, images (.cot/.cop)
  crates/c1core/    # analiza, wyprawy, dziennik zdarzeń, geo (klastrowanie, geokodowanie, GPX)
  crates/c1index/   # tantivy (schemat, facety, zapytania, Filter) + redb (magazyn, kolejka) + rstar
  crates/c1ai/      # VisionProvider: claude, gemini_agy, siglip (lokalny, ONNX); prompty, ai_runs
  crates/c1cat/     # CLI (clap): zastępuje Pythonowy c1cat
  app/src-tauri/    # okno, komendy Tauri, protokół c1img://
  app/ui/           # Svelte
  plugin/           # skills/ + .claude-plugin/ (wywołuje c1cat.exe)
  legacy/c1cat-py/  # przeniesiony Python, wzorzec do testów różnicowych
  tests/fixtures/   # schema.sql z prawdziwego katalogu
```

## Architektura danych: bazy nie-SQL, wbudowane w aplikację
Cel: filtr z licznikami (facetami) poniżej 10 ms, wyszukiwanie tekstu poniżej 30 ms na 100 tys.+ zdjęć. W aplikacji nie ma żadnego SQL. SQLite dotyka tylko kod synchronizacji, bo katalog C1 jest w tym formacie.

**1. Indeks: `tantivy`.** Silnik wyszukiwania typu Lucene/Elasticsearch, w czystym Rust i wbudowany w aplikację, z własnym trwałym formatem segmentów na dysku. Jeden dokument to jeden wariant zdjęcia:
- **Pola tekstowe:** nazwa pliku, opis, nagłówek, opis AI, miejsce, słowa kluczowe. Polski stemming i usuwanie znaków diakrytycznych, wyszukiwanie przybliżone i po prefiksach.
- **Facety hierarchiczne:** `/kw/miejsca/polska/wroclaw`, `/album/...`, `/folder/...`, `/date/2026/05`, `/camera/...`, `/lens/...`, `/geo/kraj/miasto`, `/category/...`, `/ai/status`. Liczniki dla całego drzewa słów kluczowych i albumów przychodzą w jednym zapytaniu.
- **Fast fields (kolumnowe):** rating, kolor, data, ISO, ogniskowa, przysłona, orientacja, wymiary, ostrość, odcień dominującego koloru, lat/lon. Służą do filtrów zakresowych, sortowania i agregacji (histogramy dat, rozkład ocen).
- **Aktualizacje:** zmiana gwiazdek czy tagu to usunięcie i dodanie dokumentu, potem commit w paczkach (~co 200 ms) i odświeżenie czytnika. Interfejs widzi zmianę od razu, bo trzyma ją lokalnie, zanim commit się zakończy.
- **Geo:** zapytanie zakresowe po lat/lon (fast fields) plus `rstar` w pamięci do widoku mapy.

**2. Magazyn danych: `redb`.** Wbudowana baza klucz–wartość z transakcjami ACID, w czystym Rust. Tabele (klucz, potem wartość serializowana przez `serde`/`postcard`):
- `photo/<vpk>`: pełny rekord zdjęcia (metadane, EXIF, ścieżki, wartości z C1 w chwili ostatniej synchronizacji). To źródło, z którego budowany jest indeks `tantivy`, więc indeks zawsze da się odbudować bez katalogu C1.
- `analysis/<vpk>`: paleta, histogram, ostrość, hash percepcyjny, motyw.
- `ai/<vpk>/<run>` i `ai_runs/<id>`: sugestie i statusy, prompty, model, koszt.
- `queue/<seq>`: kolejka zmian do C1.
- `kwtree`, `albums`: kopie struktur C1.
- `sync_state`: znacznik ostatniej synchronizacji i hashe wierszy.

**3. Opcjonalnie: bitmapy roaring w RAM**, budowane z `redb` przy starcie. Tylko jeśli benchmark pokaże, że liczniki facetów w `tantivy` przekraczają 10 ms.

**4. Katalog C1:** wyłącznie źródło i cel synchronizacji (`rusqlite`, tylko w `c1core::catalog`). Przy aktualizacji przyrostowej czytane są tylko wiersze zmienione od ostatniej synchronizacji (`ZDATEMODIFIED` i porównanie hashy). Zmiany trafiają do `redb`, a stamtąd do `tantivy`.

Odrzucone: Meilisearch, Typesense i Elasticsearch (osobne serwery do zainstalowania obok aplikacji desktopowej) oraz MongoDB i SurrealDB (słabsze w facetach i wyszukiwaniu tekstu niż `tantivy`).

**Bramka w etapie 0 (benchmark):** syntetyczne 250 tys. dokumentów × 2000 słów kluczowych. 95. percentyl poniżej 10 ms dla 3–5 filtrów z licznikami i poniżej 30 ms dla tekstu z filtrami. Start aplikacji (otwarcie indeksu) poniżej 1 s.

**Stan aplikacji w `redb`, szczegóły:**
  - wyniki analizy (kolory, ostrość, histogram, motyw),
  - sugestie AI (status: zaproponowane, przyjęte, odrzucone),
  - **kolejka zmian** (rating, kolor, słowa kluczowe, opis, album),
  - opcjonalnie embeddingi.
- **Synchronizacja do C1.** Edycje w aplikacji trafiają natychmiast do kolejki, więc działają też przy otwartym C1. Przycisk „Sync do C1” jest aktywny tylko przy zamkniętym C1 i używa `safety.writer` (backup, `BEGIN IMMEDIATE`, sprawdzenie drzewa słów kluczowych). Przed zapisem pokazuje podgląd różnic.
- **Synchronizacja z C1.** Po aktualizacji indeksu z katalogu aplikacja porównuje wartości z kolejką. Gdy to samo pole zmieniło się po obu stronach, pokazuje konflikt do rozstrzygnięcia.
- **Dodatkowo w `redb`:** `trips/<id>` (wyprawy), `events/<ts>/<seq>` (dziennik zmian, potrzebny do time travel), `geocache/<cell>` (wyniki geokodowania).

## Kontrakt źródła danych (`c1model` + trait `PhotoSource`)
Aplikacja, indeks, mapa, AI i synchronizacja znają tylko **model kanoniczny i trait**. Capture One to jedna z implementacji (`crates/source-c1`). Kolejne źródło dodaje się jako nowy crate, bez zmian w aplikacji.

**Model kanoniczny** (`crates/c1model`, `serde`, wersjonowany przez `MODEL_VERSION`):
- `PhotoId { source: SourceId, ext: String }`: globalny identyfikator. `ext` to identyfikator w źródle, np. `variant_pk` w C1.
- `Photo`: `id`, `asset_id` (wspólny dla wariantów jednego pliku), `file` (nazwa, ścieżka, rozmiar, `online: bool`), `captured_at` (strefa czasowa opcjonalna), `imported_at`, `exif` (aparat, obiektyw, ISO, czas, przysłona, ogniskowa, wymiary, orientacja), `rating: Option<u8>`, `color: Option<ColorLabel>`, `keywords: Vec<KeywordPath>`, `iptc` (tytuł, opis, nagłówek, autor, copyright), `place` (miasto, region, kraj, lokalizacja), `geo: Option<GeoPoint{lat, lon, alt, source: Exif|Manual|Gpx|Geocoded}>`, `collections: Vec<CollectionId>`, `edited: bool`, `fingerprint: u64` (hash rekordu, do synchronizacji przyrostowej).
- `KeywordNode`, `Collection { id, name, kind: Album|Group|Smart|Folder|Project, parent }`.
- `Change`: zbiór operacji `SetRating`, `SetColor`, `AddKeywords`, `RemoveKeywords`, `SetIptc`, `SetPlace`, `SetGeo`, `AddToCollection`, `RemoveFromCollection`, `CreateCollection`. Każda z polem `base` (wartość oczekiwana w źródle, do wykrywania konfliktów).
- `ImageTier`: `Thumb` / `Preview` / `Original`. `ImageRef` to bajty albo ścieżka plus `ColorTransform` (np. balans bieli dla `.cop`).

**Trait** (async, `Send + Sync`):
```rust
trait PhotoSource {
  fn info(&self) -> SourceInfo;                     // id, nazwa, wersja, Capabilities
  fn capabilities(&self) -> Capabilities;           // które pola i Change są zapisywalne, czy są podglądy, geo, kolekcje
  async fn snapshot(&self, since: Option<Cursor>) -> Result<ChangeStream>; // Upsert(Photo) | Delete(PhotoId) | Tree(..) | Collections(..) + nowy Cursor
  async fn image(&self, id: &PhotoId, tier: ImageTier) -> Result<Option<ImageRef>>;
  async fn write_status(&self) -> WriteStatus;      // Ready | Locked{by: "CaptureOne.exe"} | ReadOnly
  async fn plan(&self, changes: &[Change]) -> Result<ApplyPlan>;    // dry run: różnice i konflikty z `base`
  async fn apply(&self, plan: ApplyPlan) -> Result<ApplyReport>;    // atomowo, z backupem, gdy źródło to wspiera
}
```

- **Testy zgodności** (`crates/c1model/conformance`): jeden zestaw testów, który musi przejść każda implementacja. Obejmuje: przyrostowe `snapshot` po `apply`, idempotencję, wykrywanie konfliktów, odmowę przy `Locked`, możliwości zgodne z rzeczywistością.
- **Kandydaci na kolejne źródła:**
  - `FolderSource`: folder plików z EXIF i XMP sidecar, zapis do XMP.
  - Lightroom Classic (`.lrcat`).
  - digiKam.
  - Immich lub PhotoPrism (REST).
  - Google Photos (tylko odczyt).
- **Kilka źródeł naraz:** indeks i UI obsługują je od początku; `source` jest facetem.

## Mapa
MapLibre GL JS w Svelte. Kafelki wektorowe przez OpenFreeMap albo Protomaps PMTiles (jeden plik offline). Rust serwuje dane geo przez komendę Tauri, z tym samym `Filter` co siatka miniatur.

**Widok zależny od oddalenia (jak punkty InPost):**

| Zoom | Widok |
|---|---|
| 0–5 (świat, kraje) | Okręgi klastrów z liczbą zdjęć, wielkość ~ log(liczby). Kolor wg wyprawy albo gęstości. Opcjonalnie mapa cieplna. |
| 6–11 (region, miasto) | Klastry jako kafelek miniatury najlepszego zdjęcia (najwyższy rating, potem ostrość) z liczbą w rogu. Najechanie pokazuje 4–9 miniatur. |
| 12–16 (ulica) | Pojedyncze pinezki z miniaturą. Zdjęcia z tej samej pozycji (seria) rozkładają się po kliknięciu w spiralę. |
| 17+ | Pinezki z kierunkiem zdjęcia, jeśli EXIF go ma (`GPSImgDirection`). |

- **Klastrowanie w Rust**, dzięki czemu szybkie przy 100 tys.+: siatka geohash lub kafelki zależne od zoomu, liczone z `rstar` na zbiorze po filtrach. Zwracane są tylko klastry widoczne w kadrze (~1–3 ms). Odpowiednik algorytmu `supercluster`.
- **Mapa jako filtr:** zaznaczony prostokąt lub lasso staje się filtrem geo dla siatki. Kliknięcie klastra filtruje siatkę do jego zdjęć.
- **Edycja lokalizacji:**
  - przeciągnięcie pinezki (jednej lub zaznaczonych);
  - przeciągnięcie zdjęć z paska miniatur na mapę nadaje im współrzędne;
  - pole „Szukaj miejsca” (geokodowanie przez Photon/Nominatim, z cache) ustawia współrzędne i pola miejsca;
  - przycisk „Uzupełnij miasto/kraj” robi geokodowanie odwrotne, offline z bazy miast GeoNames;
  - import śladu GPX z wyprawy przypisuje współrzędne po czasie wykonania zdjęcia, z przesunięciem strefy czasowej.

  Każda edycja to `Change::SetGeo` i `SetPlace` w kolejce, z cofaniem. Uwaga dla C1: współrzędne są zapisane na obrazie (`ZIMAGE`), nie na wariancie, więc zmiana dotyczy wszystkich wariantów danego zdjęcia. UI to sygnalizuje.

## Time travel: oś czasu i wyprawy
Dwa wymiary czasu.

**1. Czas wykonania zdjęć: wyprawy.**
- **Automatyczne wykrywanie wypraw:** grupowanie zdjęć po czasie i odległości. Nowa wyprawa zaczyna się po przerwie dłuższej niż X godzin albo po skoku dalej niż Y km od „domu” (domyślnie 36 h i 150 km, do ustawienia). Nazwa jest proponowana z geokodowania i dat, np. „Gruzja · 3–14.05.2026”.
- **Edycja wypraw:** łączenie, dzielenie, zmiana nazwy. Wyprawy zapisane w `redb` są facetem `/trip/...`. Opcjonalnie eksport jako album do C1.
- **UI:** pozioma oś czasu nad siatką i mapą, z histogramem zdjęć na dzień, tydzień lub miesiąc. Zaznaczenie zakresu działa jako filtr, a kolorowe pasy oznaczają wyprawy.
- **Odtwarzanie:** suwak przewija czas, na mapie rysuje się trasa (linia między kolejnymi pozycjami), a zdjęcia pojawiają się w miarę przesuwania suwaka.

**2. Czas w katalogu: jak zmieniała się kolekcja.**
- **Dziennik zdarzeń:** każda synchronizacja zapisuje różnice jako zdarzenia (dodane, usunięte, zmiana gwiazdek, słowa kluczowego, albumu, lokalizacji), ze znacznikiem czasu i źródłem (C1, aplikacja, AI).
- **Historia wstecz:** od daty importu (`imported_at`) da się odtworzyć, co i kiedy doszło. Dokładna historia edycji jest dostępna od pierwszego uruchomienia aplikacji.
- **Widoki:**
  - „Stan na dzień X” (ile zdjęć, jakie oceny, słowa kluczowe);
  - „Co doszło z wyprawy” (zdjęcia z wyprawy podzielone na import, ocenę i publikację);
  - wykres przyrostu kolekcji;
  - historia pojedynczego zdjęcia (kto i kiedy zmienił ocenę lub tagi);
  - porównanie dwóch dat.
- **Historia jako wartość, nie tylko log:** w razie pomyłki dowolny stan z historii da się zamienić w zbiór `Change` i przywrócić.

## Projekty: sekwencje, wersje i ich historia
Książki, wystawy i reportaże układane ze zdjęć katalogu. To nie są projekty Capture One (`CollectionKind::Project`), które są tylko grupą albumów. Projekt sam niczego nie zapisuje do katalogu; eksport wersji do albumu C1 to osobny krok (P3), przez zwykłą kolejkę zapisów.

**Model (`crates/c1projects`, czysty: serde i uuid, bez I/O).**
- `Project { id, meta: ProjectMeta { name, note }, created, modified, versions: [Version { id, meta: VersionMeta }], current }`. `VersionMeta { name, status: Draft | Review | Final, note, from: Option<(VersionId, Rev)> }`. Metadane nie są objęte historią.
- Każda wersja to osobny dokument `Doc { schema, pool, sequence }`:
  - `pool`: kandydaci, `PoolEntry { photo: PhotoRef { key, name }, note }`. Zdjęcie jest wskazane kluczem `PhotoId::key`, a nazwa pliku zostaje, żeby było co pokazać, gdy katalog go już nie ma;
  - `sequence`: `Section { id, title, note, slots: [Slot { id, kind, note }] }`;
  - `SlotKind = Photo { stack, chosen } | Placeholder { Wanted | BlankPage | Pause, label } | Text { text }`. `stack` to zdjęcie i jego alternatywy (niepusty, bez powtórzeń), `chosen` to to, które widać.
- Niezmiennik: każde zdjęcie ze slotu jest w puli. Usunięcie z puli zdjęcia użytego w sekwencji to błąd.
- Id (`ProjectId`, `VersionId`, `SectionId`, `SlotId`) to uuid. Sloty i sekcje zachowują id przy forku, więc wersje da się porównywać slot po slocie (P2).
- Wszystkie struktury czytają się z `#[serde(default)]`. Dokument i projekt mają pole `schema` (`SCHEMA = 1`): dokument z nowszym schematem albo slotem nieznanego rodzaju otwiera się tylko do odczytu. Nieznany status wersji czyta się jako `Status::Unknown`, więc projekt dalej się listuje, otwiera i usuwa.

**Operacje (`Op`, tylko dopisywane).**
- Pula: `AddPhotos` (już obecne zostają, gdzie były), `RemovePhotos`, `NotePhoto`.
- Sekcje: `AddSection`, `RenameSection`, `NoteSection`, `MoveSection`, `RemoveSection` (razem ze slotami).
- Sloty: `InsertSlots`, `MoveSlots` (kilka slotów, z dowolnych sekcji, do sekcji za id), `RemoveSlots`, `NoteSlot`, `SetKind`.
- Stosy: `Stack` (sloty dołączone jako alternatywy do jednego), `Unstack` (każda alternatywa we własnym slocie, z id podanymi w operacji), `AddAlternate`, `RemoveAlternate`, `Choose`.
- Pozycja to zawsze „za id” (`after: None` to początek), nigdy indeks. `MoveSlots` z `after` wśród przenoszonych slotów idzie za najbliższym wcześniejszym slotem, który zostaje. Nowe id są w operacji (puste, nil, to błąd), więc odtworzenie daje to samo.
- `apply(doc, ops)` jest atomowe: cała paczka albo nic (praca na kopii dokumentu, podmiana na końcu).
- Format to JSON z tagiem `op`. Nieznany wariant w zapisanej historii czyta się jako `Op::Unknown`: zastosowanie go to błąd, a dokument otwiera się do odczytu w stanie sprzed tej rewizji. Operacje z okna (`project_edit`) są czytane ściśle: nieznana operacja, rodzaj slotu albo pole to błąd z nazwą.

**Historia (`c1projects::history`, czysta).**
- Drzewo rewizji na dokument: `Revision { parent, at, label, ops, name, coalesce, depth }`, numerowane od 0 w kolejności powstania. `Head { rev, last, redo }`.
- Odczyt (`materialise`): najbliższy snapshot na ścieżce do korzenia i operacje po nim. Snapshot jest przy rewizji 0 i co 64 rewizje w dół każdej ścieżki (`depth` liczy rewizje od ostatniego snapshotu), więc odczyt odtwarza najwyżej 63 paczki.
- Undo, redo i przywrócenie tylko przesuwają `head`; nic nie jest kasowane. Edycja po undo zaczyna gałąź obok cofniętych rewizji. Paczka, która niczego nie zmienia, nie tworzy rewizji.
- Łączenie (`coalesce`): klucz to rodzaj zmiany z paczki plus id, na których działają jej operacje (`note:<slot>`), więc notatki w dwóch slotach to dwa kroki. Paczka z tym samym kluczem co rewizja w `head`, do 2 s po ostatniej dołączonej (okno się przesuwa, ale najwyżej do 10 s od pierwszej paczki rewizji), dołącza do niej, jeśli `head` jest najnowszą rewizją (nic na niej nie zbudowano), nie jest rewizją 0 i nie ma nazwy. Nazwę nadaje `ProjectBook::name_revision` (komenda `project_name_revision`, P2). Dołączenie do rewizji ze snapshotem zapisuje snapshot od nowa.
- Fork: nowy dokument, którego rewizja 0 to dokument źródła w danej rewizji, z tymi samymi id; `VersionMeta.from` mówi skąd.
- Diff, cherry-pick, nazwane migawki, status nadający nazwę i awans alternatyw to faza P2 (niżej, *Wersje*); `flow`, szablony i arkusze to P4–P6.

**Magazyn (`crates/c1index/src/projects.rs`, `ProjectBook`).**
- Plik `library/projects.redb`, otwierany w `Library::open_with` jak inne „books”: to praca użytkownika, przeżywa przebudowę magazynu.
- Tabele: `projects` (id projektu → `Project`), `heads` (id wersji → projekt i `Head`), `revs` ((wersja, rev) → `Revision`), `snaps` ((wersja, rev) → `Doc`), `meta` (`schema` pliku: plik z nowszym schematem da się czytać, ale nie zmieniać). Projekt, którego nie da się odczytać, wypada z listy z wpisem w logu i da się go usunąć (wersje znajdowane po `heads`). Rekordy to JSON, jak wyprawy, bo `postcard` nie zniesie brakujących pól ani nieznanych wariantów.
- Każda zmiana (edycja, undo, redo, przywrócenie, fork) to jedna transakcja zapisu: odczyt `head`, materializacja, `apply`, zapis rewizji, snapshotu i `head`. Wersja nigdy nie pokazuje połowy edycji.
- `Library::project_photos(keys)` mówi, co się stało ze zdjęciami projektu: `Ok`, `Missing` (nie ma go w bibliotece), `Trashed` (kosz źródła), `Binned` (kosz aplikacji), `Hidden`, `Offline` (plik nieosiągalny), pierwszy pasujący stan, z wierszem do miniatury.
- Komendy Tauri (`app/src-tauri/src/projects.rs`): `project_list`, `project_create`, `project_update`, `project_delete`, `project_get`, `project_doc`, `project_edit`, `project_undo`, `project_redo`, `project_photos`, `project_add_rows`; typy i wywołania w `app/src/lib/api.ts`.
- **Pula per wersja, z propagacją (P1b, `c1projects::pool`, `ProjectBook::edit_many`).** Każda wersja ma własną pulę. Zmianę puli (`AddPhotos`, `RemovePhotos`, `NotePhoto`) zrobioną w jednej wersji można rozesłać do innych: zasięg `This | All | Some(ids)`, gdzie `All` to wersje z `VersionMeta.receives_pool_updates` (domyślnie true), a domyślny zasięg nowych kandydatów to `ProjectMeta.pool_scope` (domyślnie `All`). Jedna transakcja zapisu, jedna rewizja na każdą wersję, która się zmienia; wersja bez zmian nie dostaje rewizji. Reguły:
  - dodanie trafia do wersji, w których zdjęcia jeszcze nie ma;
  - usunięcie omija wersję, której sekwencja używa zdjęcia (wybrane albo alternatywa), i zgłasza ją w `kept`;
  - notatka trafia tylko tam, gdzie notatka wersji jest równa notatce źródła sprzed zmiany; inaczej konflikt w `conflicts`, a nadpisanie wymaga `overwrite`. Nic nie jest nadpisywane po cichu.
  - Zdjęcia z gridu (`project_add_rows`) idą do sekwencji tylko w wersji źródłowej; w innych wersjach tylko do puli.
- **Użycie między wersjami (`ProjectBook::usage`):** dla każdego zdjęcia z pul projektu lista (wersja, `chosen` | `alternate`), liczona z głów wersji; puste = nieużyte nigdzie.
- **Komendy P1b:** `project_pool_edit`, `project_fork` (kopia bieżącej wersji, projekt otwiera się na niej), `project_usage`; `project_add_rows` dostał `scope` i `onto` (alternatywy slotu).
- **Bramka (`c1cat bench projects`):** wersja z 1000 slotów w 10 sekcjach. `project_edit` (apply + zapis redb) p95 < 20 ms, otwarcie dokumentu < 50 ms, 5000 losowych przesunięć bez zgubionego ani powtórzonego slotu po ponownym otwarciu pliku.

**Wersje (P2).**
- **Drzewo wersji.** Fork z dowolnej rewizji (`ProjectBook::fork_with(from, rev, name, then)`): rewizja 0 nowej wersji to dokument źródła w `rev`, te same id; `then` to opcjonalna paczka zapisana jako rewizja 1 w tej samej transakcji (awans alternatyw: `Choose` dla wybranych slotów, więc jedno undo pokazuje źródło). Błąd paczki = brak wersji. `delete_version` kasuje głowę, rewizje i snapshoty; ostatniej wersji nie da się usunąć, a `current` przechodzi na wersję `from` (albo poprzednią). Wersje zrobione z usuniętej zachowują `from`.
- **Status nazywa rewizję.** Zmiana statusu na *For review* / *Final* nadaje rewizji w `head` nazwę „For review” / „Final”, jeśli nie ma własnej; w tej samej transakcji co projekt. Metadane (nazwa, status, nazwy rewizji) nie są w historii.
- **Przywrócenie** (`history::restore(revisions, head, rev)`): przodek `head` = tyle undo (cofnięte trafiają do `redo`, Ctrl+Y idzie z powrotem), rewizja z `redo` = tyle redo, inna gałąź = skok z pustym `redo`. Nic nie jest kasowane. `doc_at(version, rev)` czyta rewizję bez ruszania `head` (podgląd).
- **Diff (`c1projects::diff`, czysty).** `diff(a, b)`: sloty dopasowane po id; gdy wersje nie mają wspólnego id (nie są ze sobą spokrewnione), po zdjęciu (`chosen`), a teksty i placeholdery po treści. Sekcje po id, inaczej po miejscu. Przesunięcia to sloty spoza najdłuższego rosnącego podciągu pozycji w `a` (LCS permutacji) plus zmiana rozdziału. Zmiany: `Added { section, after }`, `Removed`, `Moved { section, after }`, `Chosen`, `Alternates`, `Note`, `Content`, `Section{Added, Removed, Moved, Renamed, Noted}`; każda ma klucz (`moved:<id>`). `after` to najbliższy wcześniejszy slot `b` obecny w `a` (kotwica w `a`).
- **Cherry-pick.** `Diff::to_ops(a, b, pick)` zamienia wybrane zmiany w operacje, stosując je po drodze na kopii `a` (kotwica, która jeszcze nie istnieje, przesuwa się na najbliższą wcześniejszą, która jest); usunięcie rozdziału najpierw wynosi sloty, które `b` zachowuje. Własność (testy): `apply(a, to_ops(diff(a, b), wszystko)) ≅ b` i ponowny diff pusty; dowolny podzbiór się stosuje. `ProjectBook::cherry_pick(target, source, seen, keys)` liczy diff na głowach obu wersji i zapisuje JEDNĄ rewizję. `seen` to głowy z porównania (`Comparison::heads`, para `ComparedAt { version, rev, stamp }`, gdzie `stamp` to skrót dokumentu, bo edycja dołączona do rewizji głowy, np. pisana notatka, nie zmienia jej numeru): gdy to nie te wersje, gdy któraś się przesunęła lub zmieniła w miejscu albo klucza już nie ma, to błąd `CHANGED_SINCE` bez zmian. `cherry_pick_at(target, At { version, rev }, …)` bierze zmiany z przeszłej rewizji (także samego `target`, H2): `seen.1` to ta rewizja, która się nie zmienia, więc odrzuca tylko ruch `target` (sam klucz `chosen:<slot>` nie mówi, które zdjęcie było widać), a okno porównuje jeszcze raz i zostawia zaznaczenia tylko przy zmianach identycznych (`changeSig`). Slot znika tylko przez własne `Removed`: usunięcie rozdziału przenosi wszystkie jego pozostałe sloty do rozdziału obok (test własności: żaden podzbiór nie gubi slotu).
- **Komendy P2:** `project_fork` (z `rev`), `project_promote`, `project_delete_version`, `project_history`, `project_restore`, `project_doc_at`, `project_name_revision`, `project_compare`, `project_cherry_pick`.
- **Historia stronami:** `history_page(version, HistoryPage { after, before, newest, named })` czyta od najnowszej (koszt to strona, nie historia) i oznacza `on_path` (ścieżka głowy, przejście w dół do najstarszej ze strony). Panel trzyma ciągły przebieg najnowszych 100 rewizji i po każdej edycji dociąga tylko nowe (plus ostatnią znaną: następna zmiana mogła do niej dołączyć); *Show older* dociąga starsze.
- **UI:** panel *Versions* po lewej (drzewo + historia z *Restore*, *Name…*, podglądem i *Branch from here…*), panel awansu alternatyw nad sekwencją, widok *Compare* zamiast sekwencji (A to zawsze otwarta wersja, więc Ctrl+Z cofa cherry-pick). Logika czysta w `lib/versions.ts`, kafelek w `SlotThumb.svelte` (wspólny ze storyboardem).
- **Bramka:** diff dwóch wersji po 1000 slotów < 50 ms (`c1cat bench projects`).

**Eksport do Capture One: ręczna kolejność albumu (P3).**
- **Fakty z bramki (C1 16.9.1, sprawdzone przez użytkownika na kopii katalogu):**
  - `ZCOLLECTION.ZSORTORDER = '-'` to sortowanie ręczne (*Sort: Manual*); inne spotkane wartości: `date`, `date_desc`, `filename`.
  - Album ręczny C1 układa rosnąco po `ZIMAGEINCOLLECTIONPROPERTIES.ZMANUALSORTINDEX` (Z_ENT 41; kolumny Z_PK, ZCOLLECTION, ZIMAGE, ZCOLLAPSED, ZMANUALSORTINDEX). Wiersz jest na OBRAZ, nie na wariant: warianty jednego obrazu mają jedno miejsce.
  - Własne wiersze działają (Z_ENT 41, Z_PK z autoinkrementacji, ZCOLLAPSED = 1, indeksy 0..n-1); przepisanie indeksów albumu już ręcznego też.
  - Wiersze obrazów spoza albumu C1 pomija, także gdy ich indeks powtarza indeks członka; dziury w numeracji nie przeszkadzają. Przeciągnięcie w C1 numeruje od nowa tylko członków.
  - Istniejące katalogi mają stare wiersze (obrazy dawno wyjęte z albumu) i indeksy -1: kod nie zakłada czystej tabeli.
- **Kontrakt.** `CollectionChange::SetOrder { id, photos }`: wymienione zdjęcia na początku w tej kolejności, pozostali członkowie za nimi we względnej kolejności, jaką mieli; zdjęcia spoza albumu pomijane. Zapisywane PO zmianach członkostwa z tego samego zapisu, więc „utwórz + dodaj + ustaw kolejność” idzie jednym zapisem. `Capabilities.ordered_albums` mówi, czy źródło to umie; `PhotoSource::album_order(id)` czyta kolejność ze źródła (`AlbumOrder { manual, sort, photos }`). `MemorySource` trzyma kolejność (`change::apply_ordered_with`); foldery odmawiają (`check_collection`). Test zgodności `conformance::check_album_order`: odwrócenie, jedno zdjęcie na początek, powrót; bez zdolności `SetOrder` ma być odrzucone, nie zgubione.
- **`source-c1` (`albums::set_order`, `albums::order`).** Warianty → obrazy (pierwszy wymieniony wariant decyduje o miejscu obrazu); obrazy członków w kolejności, w jakiej album je teraz pokazuje (ręcznie: po indeksie, bez indeksu lub -1 na końcu; inaczej wg `date`/`date_desc`/`filename`); wymienione najpierw, potem reszta; numeracja 0..k-1 tylko członków (UPDATE, a gdy brak wiersza INSERT z Z_ENT 41 i ZCOLLAPSED 1); wiersze obrazów spoza albumu są kasowane; `ZSORTORDER = '-'`; `touch` jak przy innych zmianach albumu. Testy na `schema.sql`: album bez wierszy, stare wiersze i -1, dwa warianty jednego obrazu, `SetOrder` przemieszany z `AddToCollection`/`RemoveFromCollection` w jednym zapisie, reszta wg dotychczasowego sortowania, katalog bez tabeli.
- **Kolejność reszty albumu (reguła aplikacji, nie sprawdzona w C1).** Członkowie spoza listy `SetOrder` dostają numery wg jednej stałej reguły (`albums::order`): album ręczny wg numeru, bez numeru (lub -1) za nimi jak `date`; `date` od najstarszego, `date_desc` od najnowszego, zdjęcia bez daty na końcu w obu kierunkach; inna wartość jak `date`; `filename` wg nazwy bez rozróżniania wielkości liter; remisy: nazwa (bez wielkości liter), potem obraz, potem kolejność wariantów. Bramka sprawdziła tylko indeks ręczny, więc to, że C1 pokazuje album wg daty czy nazwy dokładnie tak samo, nie jest potwierdzone; reguła jest prosta i przewidywalna, a numery pisze się tylko raz.
- **Które wersje C1.** `ordered_albums` = zapis `Tested` dla adaptera i `Adapter::ordered_albums()`: **16.9 (160906) i 16.8 (160800): tak** (w Capture One sprawdzone tylko 16.9.1; 16.8 włączone, bo schemat 16.8 ma te same tabele i kolumny, a fixture testów to schemat 16.8; jednorazowe sprawdzenie na prawdziwym katalogu 16.8 jeszcze do zrobienia); **16.5 (`Before168`) i wersje nieznane: nie** (zapis i tak wyłączony). Do tego w czasie zapisu `albums::can_order` sprawdza, czy tabela i kolumny są (`pragma_table_info`); gdy nie, zapis z `SetOrder` to `Unsupported` i nic nie jest zapisane.
- **Eksport wersji (`c1index::library::export`).** `project_album_plan(version, target)`: zdjęcia slotów w kolejności sekwencji (slot ze stosem daje `chosen`; placeholdery i teksty pomijane; zdjęcie raz, tam gdzie pierwszy raz występuje), co dojdzie, co już jest, członkowie spoza wersji (do wyjęcia tylko po potwierdzeniu, inaczej idą na koniec; zdjęcie wersji pominięte w eksporcie nigdy nie jest do wyjęcia ani do ustawienia: zostaje, gdzie jest), pominięte z powodem (brak w katalogu, kosz C1, kosz aplikacji, plik offline; ukryte są eksportowane), pary wariantów jednego obrazu (ostrzeżenie: wspólne miejsce) oraz podpisy: ile notatek różni się od podpisu zdjęcia, ile z nich zastąpi istniejący podpis, ile już jest podpisem. `project_album_queue(version, target, source, remove, captions)` kolejkuje po kolei: `Create` (nowy album) albo istniejący, dodania, wyjęcia (`remove` to klucze potwierdzone w oknie; gdy album ma już innych „do wyjęcia”, odmowa zamiast przeliczenia po cichu), opcjonalnie podpisy (`Op::SetIptc`, opis = notatka slotu, tylko gdy różna od obecnego; projekt nie ma jeszcze własnego pola podpisu), na końcu `SetOrder`. Wszystko albo nic: najpierw sprawdzenie celu (album systemowy odrzucony już w planie), zdolności źródła i `check_collection` dla `Create` i `SetOrder` po tym, co już w kolejce; gdy mimo to coś padnie w połowie, zakolejkowane jest cofane (więc ponowna próba nie robi drugiego albumu). Wcześniejszy `SetOrder` tego albumu jest cofany dopiero po zakolejkowaniu nowego. Wszystko przez zwykłą kolejkę i okno *Write*. Cel jest zapamiętany w `VersionMeta.exports: [AlbumExport { source, album, path, at }]` (`serde(default)`, jeden na źródło, kopia wersji startuje bez). Przyjmowany tylko, gdy zgadza się i id, i ścieżka (Z_PK usuniętego albumu może dostać inny album); inaczej okno pokazuje „nie znaleziono, wybierz ponownie”. Album zrobiony przez aplikację (`new:…`) po zapisie znajduje się po ścieżce (jedyny album tam).
- **UI:** *Export to Capture One album…* w menu wersji → okno: cel (ostatni album, istniejący, nowy z grupą nadrzędną), podgląd planu z liczbami, krok potwierdzenia wyjęć, pole podpisów, potem stan „w kolejce” z *Write to Capture One…*.
- **c1cat:** `album order <album> <id…>` (podgląd, `--apply` zapisuje), `album show <album> [--order] [--json]`.
- **Sprawdzenie:** `tools/record/checks/export.mjs` (CDP) na kopii katalogu: eksport do nowego albumu, odczyt kolejności przez aplikację, zmiana kolejności i ponowny eksport do tego samego albumu z wyjęciem członka, odczyt kolejności wprost z SQLite kopii.

**Książka (P4; P4a to rdzeń bez UI, P4b to okno).**
- **Wybory UX (z prototypu):** ramki = B (szablon plus edycja ramek: przesuwanie i zmiana rozmiaru przyciągają do marginesów, środków stron, innych ramek i siatki 5 mm; zmieniona rozkładówka się przypina; *Przywróć szablon* wraca do układu z sekwencji; Alt + przeciągnięcie na inną ramkę zamienia zdjęcia; bez rysowania i kasowania wolnych ramek). Kadr = B (tryb kadrowania: dwuklik, całe zdjęcie przygaszone poza ramką, przeciąganie przesuwa, rogi skalują, Enter zatwierdza, Esc anuluje; zmiana kadru NIE przypina). Podpisy = B (osobne ramki podpisów powiązane ze slotem, z numerem zdjęcia, przeciągalne; domyślnie pod zdjęciem, inaczej w dolnym marginesie; tekst to podpis z C1, nadpisywany w edycji, *Przywróć z C1* / *Zapisz do C1*).
- **Edycja (`c1projects::edition`).** Projekt ma edycje (książki; ściany w P5), każda układa jedną wersję: `Edition { schema, version, chosen, captions, crops, layout }`, gdzie `chosen` to alternatywa pokazana w tej edycji, `captions` to podpis edycji (inaczej z C1), `crops` to kadr slotu razem z kluczem zdjęcia, dla którego go ustawiono (inna alternatywa startuje od środka). `layout = Book { format, rhythm, spreads } | Unknown` (tag `type`). `Format { width, height, bleed, margins { outer, inner, top, bottom } }` w mm, domyślnie 240 × 300, spad 3, marginesy 15/20/18/26; strona lewa ma margines zewnętrzny po lewej. Prostokąty (`Rect { x, y, w, h }`) są w ułamkach strony: x 0..2 przez obie strony, y 0..1, więc zmiana formatu zachowuje układ względny. Wszystko `#[serde(default)]`, nieznany szablon, zawartość albo rodzaj układu otwiera edycję tylko do odczytu. Id (`EditionId`, `SpreadId`, `FrameId`) to uuid.
- **Trzymane są tylko przypięte rozkładówki** (`Spread { id, template: [lewa, prawa], review, after, slots, frames: [Frame { id, rect, content }] }`, `Content = Empty | Slot | Section | Text | Caption { slot } | Unknown`). Reszta jest układana z sekwencji przy każdym odczycie (`book::layout`), więc zmiana sekwencji od razu trafia do książki.
- **Przepływ (`c1projects::flow`, wspólny ze ścianami).** `interleave(order, units)`: przypięta jednostka staje w miejscu swojego pierwszego slotu w sekwencji, a gdy żadnego już nie ma, za kotwicą `after` (inaczej na początku). Gdy i kotwicy nie ma: rozkładówka z tytułem rozdziału wraca przed swój rozdział, inna idzie na koniec z `Missing`. Wolne sloty idą po kolei, każdy raz; przypięta nigdy nie jest przepisywana, nadmiar przelewa się na następne rozkładówki. Powody do przejrzenia (`Why`): `Marked` (zmieniono format), `Missing` (slotu nie ma w sekwencji: zostaje na rozkładówce), `Moved` (jej sloty nie są już po kolei).
- **Układ (`c1projects::book::layout`).** Rozdział z tytułem otwiera się zgodnie z `ProjectMeta.chapter_start` (`NewSpread`: nowa rozkładówka; `Continuous`: zaraz za poprzednim), tytuł na stronie tekstowej, a gdy tytuł wypada po lewej, pierwsze zdjęcie idzie na całą prawą. Pierwsza strona wg `first_page` (`Right`: lewa strona pierwszej rozkładówki to wyklejka, `cover`). Przypięta rozkładówka, która wypadnie na początek, nigdy nie trafia na wyklejkę: wyklejka dostaje własną pustą rozkładówkę, chyba że lewa strona przypiętej jest pusta (przypięto ją jako pierwszą). Zdjęcia idą wg rytmu (domyślnie jak w prototypie: [pusta, okno], [2 pion, margines], [rozkładówka], [margines, pusta], [2 poziom, pełna], [okno, okno]); wpis, który się nie zmieści, zastępuje szablon o tylu ramkach, ile zostało zdjęć. Tekst to strona tekstowa, pusta strona to pusta strona, pauza to pusta rozkładówka. Każde zdjęcie dostaje ramkę podpisu z numerem (pod zdjęciem, inaczej w dolnym marginesie). Id rozkładówek liczonych z sekwencji są stałe (pochodne pierwszego slotu), więc okno może się do nich odwołać.
- **Akcje okna (`book::Action`) → operacje (`EditionOp`, tylko dopisywane, tag `op`).** `plan(edition, doc, pairs, actions)` czyta każdą akcję na książce w stanie po poprzednich. Akcja na rozkładówce z sekwencji zaczyna się od `PinSpread` z pełną zawartością, więc odtworzenie historii nie potrzebuje sekwencji. Akcje: `set_template` (przypina; zawartość w kolejności czytania trafia do nowych ramek, nadmiar wraca do sekwencji, puste ramki biorą następne zdjęcia z nieprzypiętych rozkładówek, do rozdziału lub przypiętej), `move_frame` (przypina; ramka albo podpis, min. 5 mm w modelu, okno trzyma 15 mm), `swap_frames` (przypina; podpisy idą za zdjęciami), `set_text`, `set_crop` (NIE przypina), `set_caption`, `choose`, `reset_spread`, `reviewed`, `set_format` (przypięte dostają `Marked`), `set_version`. Operacje: `SetVersion`, `SetFormat`, `PinSpread`, `SetSpread`, `SetFrame`, `SwapFrames`, `SetText`, `SetCrop`, `SetCaption`, `Choose`, `ResetSpread`, `Reviewed`. `apply` jest atomowe; nic nie może trzymać slotu, który trzyma inna przypięta rozkładówka.
- **Historia.** `c1projects::history` jest generyczna (`Document`), więc edycja ma te same undo/redo, snapshoty co 64 i łączenie co wersje. Łączone są przeciągnięcia ramek, kadry, podpisy i teksty (klucz z id celu); `PinSpread` nie ma celu, więc przypięcie i przeciągnięcia po nim to jedna rewizja (jedno Ctrl+Z odpina).
- **Kadr (`c1projects::crop`, `app/src/lib/bookCrop.ts`).** `Crop { zoom, cx, cy }`: zoom 1 pokrywa ramkę, mniej mieści zdjęcie w ramce, najwyżej 4; `(cx, cy)` to punkt zdjęcia w środku ramki. Domyślnie środek na `Framing.subject`. Te same liczby po obu stronach sprawdza `crates/c1projects/crop_vectors.json` (47 wektorów z formuł prototypu: `clamped`, `placement`, `visible` jako `c1model::Crop`, `ppi`).
- **Magazyn.** Tabele `editions` (id → projekt, nazwa, `created`, `Head`), `edition_revs`, `edition_snaps` w `projects.redb`, osobno od projektu (starsze buildy ich nie ruszą). Tworzenie, zmiana nazwy i usunięcie edycji są poza historią; usunięcie projektu usuwa jego edycje. `act` to jedna transakcja: odczyt edycji, wersji i ustawień projektu, `plan`, zapis. Edycja, której wersję usunięto, układa bieżącą wersję projektu (`version_gone`).
- **Komendy:** `project_editions`, `project_edition_create`, `project_edition_rename`, `project_edition_delete`, `project_edition_layout`, `project_edition_act` (akcje czytane ściśle), `project_edition_undo`, `project_edition_redo`, `project_book_photos` (kształt, rozmiar w px, podpis z C1, środek tematu), `project_edition_caption_to_source` (*Zapisz do C1*: `Op::SetIptc` przez zwykłą kolejkę; edycja trzyma swój tekst, aż katalog go ma (`Library::settle` po zapisie), dopiero wtedy wraca do podpisu z C1, więc odrzucona edycja w kolejce niczego nie gubi). Podpis równy podpisowi z C1 zapisuje się jako „za C1”. Typy i wywołania w `api.ts`; przyciąganie ramek w `lib/book.ts`.
- **Podglądy (`c1index::previews`).** Duże podglądy (`/preview`, `/large`) są trzymane na dysku w `<dane>/previews`, z notą, z czego powstały (plik, rozmiar, czas zmiany, sposób renderu, czas zmiany pliku z kolorami), i robione od nowa tylko po zmianie. Nota jest brana przed dekodowaniem i sprawdzana po nim (plik przepisany w trakcie: pokazany, nie trzymany) i ma wersję renderera (`RENDER`, podbijana przy każdej zmianie wyglądu podglądu). Najwyżej 2 naraz (bramka jak przy miniaturach), dwa żądania tego samego zdjęcia dzielą jedno robienie, powyżej 1 GB odchodzą najdawniej używane. Protokół obrazów odpowiada jako future: trzymany podgląd idzie z puli blokującej, a do zrobienia czeka na kolejkę (`turns.rs`) bez trzymania wątku, `/large` przeglądarki przed `/preview` książki i siatki.
- **Bramka (`c1cat bench projects`, 1000 slotów):** zmiana w oknie książki (`project_edition_act`, mierzone tylko przyjęte, połowa to ciągnięcia łączone w krok) p95 < 20 ms, odczyt książki (`project_edition_layout`) < 50 ms, też ze wszystkimi rozkładówkami przypiętymi; po 300 losowych zmianach każdy slot w książce dokładnie raz. `c1cat bench previews` mierzy podgląd robiony za każdym razem wobec trzymanego.
- **Okno (P4b, `BookEditor.svelte`, `lib/bookView.ts`).** Widok *Spreads* obok *Sequence*, pula zostaje. Menu *Book ▾*: edycje (nowa, nazwa, usunięcie, *Lays out* = wersja). Ciągnięcie ramki rysuje tylko w oknie (rAF), bez IPC w trakcie, jedno `act` na puszczenie; strzałki 1/5 mm, Ctrl+strzałki rozmiar, Alt+← → zamiana, wysyłane raz po 400 ms. Pasek rozkładówek rysuje tylko widoczne, same miniatury; duże ramki biorą podgląd po 300 ms bezruchu. Klawisze w `shortcuts.ts` (miejsce *Spreads*). Sprawdzenie CDP: `tools/record/checks/book.mjs` (1000 slotów otwiera się < 300 ms).

**Ściany (P5; P5a to rdzeń bez UI, P5b to okno).**
- **Wybory UX (z prototypu, 2026-12-10):** przeciąganie jak w książce (zwykłe przesuwa odbitkę swobodnie, z przyciąganiem; Alt i upuszczenie na inną zamienia), rzędy zrównoważone (ile rzędów ustawia się samemu), historia płynie przez ściany jak przez strony, jedna standardowa rama wystawy z rozmiarem własnym dla wybranych odbitek (także dowolnym), pasek całej sali nad dużą ścianą z przełącznikiem *jedna ściana naraz*.
- **Model (`c1projects::walls`).** `Layout::Walls(Walls)` (tag `walls`): `Walls { hang, walls, inserts, frames, prints }`. `Hang { centre_mm 1450, frame, side_mm 300, top_mm 200, floor_mm 600, chapter_start: NewWall | Continue }`. `Wall { id, name, width_mm, height_mm, arrange, pin }`, `Arrange { kind: Row | Rows{n} | Grid{cols} | Symmetric, align: Centre | Top | Bottom, gap_mm }`. Ramy (`c1projects::frames`, P5c): wystawa trzyma własne kopie ram (`ShowFrame { frame, from }`), `hang.frame` wskazuje domyślną, a `prints` ramę odbitki i to, co w niej jej własne (`PrintFrame { frame, fit, size, mat_mm, face_mm }`). `FrameSize::Exact { w, h, turns }` albo `LongEdge { long }`; `outer` mówi, czy to rozmiar zewnętrzny (lico w środku), czy szyby. Zdjęcie o innych proporcjach jest wpasowane (`Fit`) albo przycięte do okna (`Fill`). Biblioteka ram użytkownika: `library.json` w katalogu konfiguracji, nigdy nie nadpisywana, gdy ma coś z nowszej wersji. Wszystko w całych mm. Nieznany rodzaj, wyrównanie, rama albo początek rozdziału otwiera edycję tylko do odczytu; `SCHEMA` się nie zmienia, a 0.13 czyta ściany jako `Unknown`.
- **Przypięta ściana** (`WallPin { slots, offsets }`) trzyma swoje odbitki w kolejności i przesunięcia ręczne względem miejsca z układu (przesunięcie żyje w przypięciu, więc nie przechodzi na inną ścianę). Przeniesienie odbitki ręką przypina ścianę (jak `MoveFrame` rozkładówkę), *Reset print* zdejmuje przesunięcie, *Reset wall* odpina.
- **Przepływ (`walls::layout`).** Kolejność z `overlay::effective` bez pominiętych; pauza w historii i przerwa własna (`Insert` rodzaju `Break`, te same operacje i przenoszenie do sąsiada co w książce) zaczynają nową ścianę, rozdział też, gdy `chapter_start = NewWall`. Wolne ściany biorą zachłannie tyle, ile mieści układ w czystym polu ściany; przypięta ściana to bariera: wolne odbitki przed nią w kolejności idą tylko na wolne ściany przed nią w sali, reszta trafia do `unplaced` z powodem (`no_room`, `before_pinned`). Przypięta nigdy nie gubi odbitek, mówi `over_w`/`over_h`; przypięta bez żywych slotów nie jest barierą (`Missing`). Rzędy: podział w kolejności minimalizujący najszerszy rząd (DP); siatka: komórki największej ramy, krótki ostatni rząd od lewej; symetria: jeden rząd, lustrzane pary dzielą szerokość komórki. Blok wyśrodkowany na linii środka i w poziomie.
- **Kształty zdjęć:** `Library::shapes(keys)` (rozmiar jak pokazany, po obrocie i kadrze w C1), cache na generację indeksu; trafia do `edition_layout` i `act_walls` jako domknięcie. Nieznany kształt to 3:2 z `shape_known: false`.
- **Akcje (`walls::Action`) → operacje.** Wspólne z książką mają ten sam JSON (`set_version`, `leave_out`, `bring_back`, `move_local`, `follow_story`); własne: `move_print`, `reset_print`, `swap_prints` i `step` (to `MoveLocal` + jałowe `FollowOrder` + `PinWall`, więc kolejność zostaje zmianą `Moved` wobec historii i idzie do niej przez *Apply to story*), `reset_wall`, `break_after`, `remove_break`, `add_frame`, `set_frame`, `remove_frame`, `set_print_frame`, `set_print_own`, `reset_print_own`, `save_as_frame`, `set_hang`, `add_wall` (z `like`: rozmiar, układ i odstęp nowej ściany z *Settings › Walls*, tak jak dwie pierwsze ściany nowej wystawy — `NewWall`), `remove_wall`, `move_wall`, `set_wall`. Nowe `EditionOp`: `AddWall`, `RemoveWall`, `MoveWall`, `SetWall`, `SetHang`, `AddShowFrame`, `SetShowFrame`, `RemoveShowFrame`, `SetPrintFrame`, `PinWall`, `UnpinWall`, `SetOffset`; przeciągnięcie i szturchnięcia po nim łączą się w jedną rewizję (klucz `print:<slot>`).
- **Magazyn i komendy.** `EditionHead.kind` (brak: książka) pozwala `project_edition_act` wybrać parser akcji bez otwierania edycji; `create_edition_of(kind)`, `edition_kind`, `edition_layout(id, shapes)` (`EditionLayout.walls`), `act_walls`. `project_edition_create` bierze `kind`.
- **Bramka (`c1cat bench projects`):** 1000 slotów na 20 ścianach po 25 m w dwóch rzędach: odczyt ścian < 50 ms, akcja p95 < 20 ms (jak książka).

**Eksport (#189, krok 1: MVP; #140 i dalsze kroki później).** Z książki wychodzi folder HTML, a PDF robi z niego przeglądarka. Powód: słowa (podpisy, tytuły, teksty) składa webview, tak samo jak w edytorze, więc łamanie wierszy i kroje się zgadzają; własny zapis PDF-a wymagałby osadzania fontów i własnego łamania. Trzy warstwy, każda do użycia bez następnej.
- **Publikacja (`c1projects::publish`, czysta).** `Publication { title, page: PageSize { width, height, bleed } (mm), binding: Left | Right, starts: Left | Right, pages: [Page { number, items }] }`, `Item = Photo { rect, key, window } | Text { rect, text, role: Caption | Title | Body | Folio, number }`. `rect` leży na jednej stronie (mm od lewego górnego rogu cięcia), `window` to część zdjęcia, którą pokazuje (ułamki 0..1), czyli kadr już zastosowany. `from_book(layout, doc, edition, title, photos)` bierze układ książki, historię wersji, edycję i funkcję `klucz → Shown { size, subject, caption }`: rozkładówki stają się stronami w kolejności czytania (lewa strona pierwszej rozkładówki pomijana, gdy to wnętrze okładki); numery stron z `Laid.pages`. Kadr liczony jak w edytorze (`crop.rs`: środek na obiekcie, `clamped`, `placement`), potem przecinany z ramką i ze stroną: zdjęcie przez rynnę daje dwa elementy z oknami, które się stykają, a „Fit” daje prostokąt mniejszy od ramki. Numer strony (`Folio`) jest tam, gdzie edytor go rysuje. Puste teksty i ramki, placeholdery i brakujące zdjęcia nie dają elementu, tylko ostrzeżenie (`page 12: photo missing (…)`); pusty podpis jest zwykły i ostrzeżenia nie ma. Nieznane (`Content::Unknown`, nowsza rola) nie przewraca niczego.
- **Impozycja (ten sam moduł).** `impose(&Publication, Pages | Spreads | Booklet) -> [Sheet { front, back }]`, strona to `One(i)` albo para `Two([Option; 2])` (pusta strona to `None`). `Spreads` respektuje `starts` (pierwsza rozkładówka `[pusta, 1]`), `Booklet` (zszywany grzbietem) dla książki zaczynającej się na lewej stronie dodaje pustą stronę na początku (żeby rozkładówki zostały rozkładówkami po złożeniu), potem dopełnia do wielokrotności 4 pustymi na końcu: arkusz *k* ma z przodu `n−2k, 2k+1`, z tyłu `2k+2, n−2k−1`; oprawa po prawej odbija strony.
- **Wyjście (`crates/c1publish`).** `write_html(publication, dir, źródło obrazów, Options { max_px, quality })` zapisuje `index.html` (zin online: rozkładówka na raz, strzałki, kliknięcie lewej lub prawej połowy, przeciągnięcie, licznik, `#p=N`, na wąskim lub pionowym ekranie po jednej stronie), `print.html` (`@page` w rozmiarze cięcia, jedna strona na arkusz), `booklet.html` (arkusze po dwie strony obok siebie, `@page` dwa razy szerszy, front i tył po kolei) i `img/`. Markup strony powstaje raz i służy wszystkim trzem plikom; rozmiar tekstu to `--u` (setna część szerokości rozkładówki, odpowiednik `cqw` z edytora: w mm w plikach do druku, `2cqw` w zinie), z CSS-em `.words-frame`, `.capf` i `.folio` z `BookEditor.svelte`. Obrazy: okno wycięte ze źródła, zmniejszone do `max_px` (nigdy powiększane), JPEG, nazwa to skrót z (klucz, okno, rozmiar), więc takie same elementy dzielą plik, a drugi eksport daje te same pliki; źródło każdego zdjęcia czytane raz. Folder jest samowystarczalny: bez frameworków, bez żądań sieciowych, działa z `file://`. `export` buduje w folderze obok i przenosi gotowe pliki, więc nieudany eksport zostawia poprzedni; odmawia zapisu do niepustego folderu bez znacznika `c1-export.json` (książka, tytuł, lista plików), a przy ponownym eksporcie usuwa tylko pliki z tej listy (zwykłe ścieżki względne, bez `..` i dowiązań) i zostawia cudze.
- **Aplikacja.** `Library::book_publication(edition)` (ściany: błąd „not yet”), komendy `project_edition_export`, `project_export_pick_folder`, `project_export_open`; obrazy z tych samych dużych podglądów co protokół `c1img` (`Previews::get`). *Export…* w pasku książki otwiera okno (`ExportBook.svelte`, `lib/exportBook.ts`): folder, rozmiar obrazów (*Screen · 2000 px* albo *Largest*), potem wynik z ostrzeżeniami i przyciskami otwierającymi zin, booklet i folder.
- **Poza MVP:** PDF zapisywany przez aplikację (#190), booklet do prawdziwego zina z okładką, stroną grzbietu, creepem i znacznikami (#191; potrzebuje #173, #174), arkusze przeglądowe i ściany (#192; #179, #141), dopracowanie zina online (#193), PDF do druku z bleedem, ICC i oryginałami (#140). `c1cat project export` nie powstało: `c1cat` nie ma jeszcze komend projektów.

## Etapy
0. **Szkielet, kontrakt `c1model` i odczyt w `source-c1`** (dobry start nauki Rusta; kontrakt powstaje najpierw, a `source-c1` jest jego pierwszą implementacją).
   - Workspace, Tauri 2 + Svelte, CI (`cargo test`, `clippy`).
   - Python przeniesiony do `legacy/` z prostą konfiguracją `uv`. Python dostaje warstwę platformy (Windows natywnie lub WSL), żeby działał jako wzorzec testów na Windows.
   - Port na Rust części tylko do odczytu: znajdowanie katalogu, ekstrakcja z katalogu C1 do `redb` (logika zapytań z `mirror.py`, które budowały tabelę `v`), `c1index` (schemat `tantivy`, facety, budowa z `redb`), filtry (struct `Filter` zamiast 45 flag), trzy poziomy obrazów (`.cot`, `.cop` JPEG-XL z balansem bieli, osadzony JPEG z RAF/DNG).
   - Benchmark wydajności (bramka opisana wyżej).
   - Testy różnicowe odczytu: ten sam filtr daje te same `variant_pk` w Pythonie (mirror) i w Rust (`tantivy`).
1. **Przeglądarka (tylko odczyt).**
   - Drzewo po lewej: albumy, foldery, słowa kluczowe, smart albumy.
   - Siatka miniatur z wirtualizacją; podgląd: miniatura, potem podgląd JPEG-XL z balansem bieli, potem oryginał z H: przy 100%.
   - Pasek filtrów (gwiazdki, kolor, rok, aparat, słowa kluczowe), wyszukiwanie pełnotekstowe.
   - Panel metadanych i EXIF.
   - Cel wydajności: przewijanie 99 tys. miniatur bez przycięć, wyszukiwanie poniżej 150 ms.
2. **Edycja i synchronizacja.** Wymaga portu zapisu: safety (`tasklist`, wyłączny dostęp do pliku przez `CreateFile` z `share=0`, backup przez SQLite backup API), dwa wiersze metadanych, słowa kluczowe i drzewo (nested set), albumy, każde z testami różnicowymi względem Pythona.
   - Skróty jak w C1 (0–5 gwiazdki, klawisze kolorów), wielokrotne zaznaczenie.
   - Słowa kluczowe z autouzupełnianiem z drzewa, albumy i kategorie.
   - Kolejka zmian, podgląd różnic, sync w obie strony, konflikty, lista backupów z przywracaniem.
3. **Analiza lokalna (`rayon`, `image`, `imageproc`)**, liczona w tle na podglądach:
   - orientacja pion/poziom,
   - dominujące kolory (k-means i paleta),
   - histogram i ekspozycja,
   - ostrość (wariancja laplasjanu),
   - duplikaty i serie (hash percepcyjny),
   - filtry po tych cechach.
4. **Mapa i time travel.**
   - Mapa z klastrami zależnymi od zoomu, mapa jako filtr.
   - Edycja geo: przeciąganie, geokodowanie, GPX.
   - Wykrywanie i edycja wypraw, oś czasu z odtwarzaniem trasy.
   - Dziennik zdarzeń zapisywany od etapu 2 (żeby historia się zbierała), widoki historii tutaj.
5. **AI (`c1ai`).** Wspólny trait `VisionProvider`:
   - **Gemini/agy:** port `vision.py` (arkusze 6×6, prompty, parsowanie JSON), tanio dla dużych partii.
   - **Claude API:** pojedyncze zdjęcie (podgląd 1568 px), ustrukturyzowana odpowiedź. Zwraca słowa kluczowe (mapowane na istniejące drzewo), opis po polsku i angielsku, główny motyw, ocenę kompozycji i jakości, propozycję gwiazdek.
   - Ekran przeglądu sugestii: przyjmij lub odrzuć pojedynczo albo hurtem. Przyjęte trafiają do kolejki zmian.
6. **Dopracowanie.** Instalator, ustawienia (ścieżka katalogu, klucze API), obsługa wielu katalogów, opcjonalnie wyszukiwanie semantyczne (embeddingi CLIP/SigLIP), drugie źródło danych (`FolderSource`) jako sprawdzian kontraktu.

## Interfejs (wzorowany na C1)
- Ciemny motyw (#1e1e1e).
- Lewy panel z zakładkami narzędzi: Biblioteka, Metadane, Słowa kluczowe, AI, Analiza, Wyprawy, Historia.
- Na środku podgląd, pod nim pasek miniatur lub pełna siatka (przełączane jak w C1). Trzeci tryb to **Mapa** z paskiem miniatur, w którym siatka i mapa pokazują ten sam wynik filtra.
- Oś czasu jako zwijany pasek nad obszarem środkowym.
- U góry pasek narzędzi z filtrami i wyszukiwaniem; na dole pasek statusu (stan C1, liczba zmian w kolejce, przycisk Sync).

## Weryfikacja
- **Testy jednostkowe `c1core`** (`cargo test`): port 48 testów z Pythona plus nowe dla filtrów, kolejki i konfliktów, na fikstura schematu.
- **Testy różnicowe Rust vs Python** na kopiach katalogu dla każdej operacji zapisu (porównanie zrzutów tabel).
- **Test synchronizacji:** sync do kopii katalogu, potem `PRAGMA integrity_check` i `check_tree`. Na koniec ręcznie: otwarcie kopii katalogu w C1 i sprawdzenie, czy widać gwiazdki i słowa kluczowe.
- **Wydajność:** pomiar zimnego startu, przewijania siatki i czasu wyszukiwania na prawdziwym katalogu.
- **AI:** 1 arkusz w Gemini i 10 zdjęć w Claude, potem przegląd sugestii, kolejka i sync do kopii katalogu.
- **Kontrakt:** testy zgodności przechodzą dla `source-c1` i dla testowego źródła w pamięci (`MemorySource`).
- **Mapa:** klastry przy 100 tys. punktów poniżej 5 ms na każdy ruch mapy. Przeciągnięcie pinezki trafia do kolejki, a po sync współrzędne są w kopii katalogu.
- **Wyprawy:** wykrywanie na prawdziwym katalogu, ręczny przegląd 2026 roku (wyprawy wyglądają sensownie i da się je poprawić).
