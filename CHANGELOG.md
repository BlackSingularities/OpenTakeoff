## 3.16.1

- Android: aplikacja na telefonie działa bez kodu, także po aktualizacji z 3.16.0. Kod z maila aktywuje tylko program na Windows.

## 3.16.0

- Windows i Android: OpenTakeoff jest teraz aplikacją dla osób, które wspierają projekt. Pobrać może ją każdy, a do działania potrzebuje kodu z maila.
- Jeden dostęp działa w czterech aplikacjach do MSFS: LiDAR Terrain Manager, OpenTakeoff, FS Addon Toolkit i FS Opendata Scenery. Kod wpisany w jednej odblokowuje pozostałe na tym samym komputerze. Telefon prosi o własny kod na ten sam adres.
- Dotychczasowe loty nie przepadają. Z ekranu aktywacji wyeksportujesz cały dziennik bez kodu: na Windows do .oab, CSV i KML, na Androidzie do .oab i GPX.
- Po aktywacji program działa do 30 dni bez internetu.

## 3.15.1

- Android: duży dziennik lotów nie zamyka już aplikacji przy zapisie, wczytywaniu, eksporcie i synchronizacji. Loty są zapisywane i czytane po kolei, więc potrzeba na to znacznie mniej pamięci.
- Android: brak pamięci przy wczytywaniu nie jest już traktowany jak uszkodzony dziennik.
- Android: szkic lotu jest usuwany dopiero po zapisaniu lotu w dzienniku, więc przerwany zapis nie gubi lotu.

## 3.15.0

- Windows i Android: ruch VATSIM i IVAO na mapie. Włącza się w warstwach mapy (na Windows przycisk w grupie „Pogoda”). Widać samoloty z obu sieci, a lotniska z kontrolą albo ATIS mają zielony pierścień. Kliknięcie samolotu pokazuje typ, trasę, wysokość i prędkość, a kliknięcie lotniska częstotliwości i treść ATIS. Dane odświeżają się co minutę, bez konta.
- Kod parowania telefonu jest jednorazowy: po udanym parowaniu program pokazuje nowy. Wcześniej sparowane telefony łączą się bez zmian.
- Unieważnienie telefonu od razu go rozłącza. Dotąd połączony telefon mógł sterować dalej.
- Serwer telefonów ogranicza liczbę połączeń i prób parowania oraz nie przyjmuje połączeń ze stron WWW.
- Windows i Android: uszkodzony plik dziennika nie jest już nadpisywany pustym. Program odkłada go obok z dopiskiem „corrupt”, żeby dało się odzyskać loty.
- Android: pobrana aktualizacja jest sprawdzana sumą SHA-256, tak jak na Windows.
- Android: tokeny parowania nie trafiają do kopii zapasowej telefonu.
- Licencja projektu: Apache 2.0.

## 3.14.3

- Android: aplikacja nie zamyka się już, gdy pogody lotniska nie da się pobrać, np. przy lotnisku bez kodu ICAO (PL-0244) albo bez internetu.
- Windows i Android: lotnisko bez kodu ICAO na liście ulubionych lub obserwowanych nie blokuje już pogody pozostałych lotnisk. Przy takim lotnisku program podaje brak METAR-u zamiast błędu.

## 3.14.2

- Import dziennika z SimToolkitPro (CSV) na Windows i Androidzie wczytuje loty. Program nie rozpoznawał daty i godziny w tym pliku i odrzucał wszystkie wpisy.
- Import dzienników rozpoznaje więcej zapisów daty i osobno podaje, ile lotów nie ma czytelnej daty, a ile nieznane lotnisko. Mówi też, gdy baza lotnisk nie jest jeszcze wczytana.
- Windows: raport o awarii podaje zajętą i wolną pamięć oraz czas działania programu, co pomoże znaleźć przyczynę zamknięć z braku pamięci.

## 3.14.1

- Windows: pogoda na trasie w karcie Plan lotu znowu pokazuje przekrój. Od wersji 3.13.0 karta była pusta.

## 3.14.0

- Windows: zapowiedzi głosowe. Głos Windows mówi wysokości na podejściu (2500–10 ft), „Retard”, „80 knots” i „Positive rate”, ostrzega przed przeciągnięciem i przekroczeniem prędkości, a na życzenie czyta checklisty. Włącza się w Ustawieniach → Zapowiedzi głosowe.
- Windows: analiza całego lotu w dzienniku. Stabilność podejścia na 1000 i 500 ft, przekroczenia prędkości klap (znane typy), ponad 250 kt poniżej 10 000 ft, duże przechyły, przeciążenia, szybkie opadanie przy ziemi i odchyłki od planu z SimBrief. Zdarzenia są zaznaczone na torze lotu, a kliknięcie przenosi tam odtwarzanie. Klapy i podwozie ocenia w lotach nagranych od tej wersji.
- Checklisty zmieniają listę same, według fazy lotu (przycisk „Faza lotu” na karcie Checklisty). Telefon połączony z komputerem pokazuje tę samą checklistę, a odhaczenie w jednym miejscu odhacza też w drugim.
- Windows, Przyrządy: strony systemów FUEL, ELEC, HYD i DOOR obok ekranu silników, z prawdziwych danych samolotu. Pokazują się tylko strony, których dane samolot podaje.
- Android: widżet na ekran główny z METAR-em wybranego lotniska i ostatnim lotem.

- Windows: przyrządy i autopilot w samolotach z własną logiką w MSFS: FlyByWire A32NX i A380X, Headwind A330-900, Fenix A319/A320/A321, FSLabs, iniBuilds (A300, A310 i pozostałe Airbusy), Aerosoft A340-600 i CRJ, PMDG 737 i 777, iFly 737 MAX, TFDi MD-11, Leonardo Maddog, BlueBird 757, FSS E-Jets, ATR 42/72, Just Flight RJ, BAe 146 i Fokker, Synaptic A220. Nastawy i tryby są czytane ze zmiennych samolotu, a przyciski z programu i telefonu wciskają właściwe przełączniki. W X-Plane to samo dla 737 (Zibo, LevelUp) i ToLiss.
- Rozpoznawanie wielu kolejnych samolotów po nazwie (układ wyświetlaczy i panelu), na Windows i Androidzie.
- Import dziennika z Volanty i SimToolkitPro (CSV, JSON, GPX albo ZIP) na Windows i Androidzie. Ponowny import nie dubluje lotów.
- Android: zapowiedź „Retard” przed przyziemieniem znowu działa.

## 3.13.0

- Windows: pogoda na trasie. W karcie Plan lotu, obok „Mapa i profil” i „OFP SimBrief”, jest „Pogoda na trasie”: duży przekrój trasy planu z terenem, chmurami, opadami, izotermą 0 °C, strefami ryzyka oblodzenia i wiatrem na kolejnych wysokościach, każdy punkt z prognozy na godzinę przelotu nad nim. Na tym profil lotu dla poziomu i TAS z planu z czasem przelotu z wiatrem, godziną przylotu, średnim wiatrem i różnicą względem lotu bez wiatru, a u góry oś godzin i mil. Strzałkami zmienia się godzinę wylotu (do dwóch dób naprzód). Dane z Open-Meteo, bez klucza.
- Windows: zapis lotów jest w pełni automatyczny. Zniknął przycisk „Wznów zapis” z paska i panelu lotu na żywo; przycisk „Zakończ zapis” pojawia się tylko w trakcie nagrywania. Po ręcznym zakończeniu kolejny lot nagra się sam po następnym starcie.
- Android: profil pionowy trasy. W Narzędziach → Trasa przycisk „Profil pionowy trasy” otwiera przekrój lotu między dwoma lotniskami: teren, chmury, opady, izotermę 0 °C, strefy ryzyka oblodzenia i wiatr na kolejnych wysokościach, każdy punkt z prognozy na godzinę przelotu nad nim. Na tym profil lotu (wznoszenie, przelot, zniżanie) z czasem przelotu z wiatrem, średnim wiatrem i różnicą względem lotu bez wiatru. Wysokość wybiera się z listy, przy każdej widać czas lotu, a najszybsza jest wyróżniona. Suwak zmienia godzinę wylotu w ciągu dwóch dób, a dotknięcie przekroju pokazuje wiatr, temperaturę i chmury w danym miejscu. Dane z Open-Meteo, bez klucza.
- Android, kokpit na żywo: panele obok wyświetlaczy (radio, autopilot, systemy) dają się przewinąć do końca. Pokrętła brały każdy ruch palca dla siebie, więc np. panel ATC pod radiem zostawał ucięty. Gdy panel się nie mieści, z prawej jest pasek przewijania: przeciągnięcie przewija, dotknięcie przeskakuje o ekran. To samo w kolumnie zakładek na telefonie poziomo.
- Android: karty radiali i kołowania na mapie nie wychodzą poza ekran przy telefonie poziomo, tylko się przewijają.

## 3.12.5

- Obok „Postaw kawę” jest teraz także link PayPal do wsparcia rozwoju.

## 3.12.4

- Windows: gdy program nie może się uruchomić (np. brak sterownika karty graficznej po instalacji Windows), nie znika już bez słowa. Pokazuje okienko z przyczyną błędu, najczęstszymi rozwiązaniami i ścieżką do dziennika programu, a jednym kliknięciem otwiera folder z plikiem opentakeoff.log do dołączenia do zgłoszenia.

## 3.12.3

- Windows: program nie kończy już pracy awarią „WGPU surface validation error in get_current_texture”, gdy system odbierze mu kartę graficzną (reset lub aktualizacja sterownika, brak pamięci GPU przy symulatorze). Okna powstają po chwili na nowo w tym samym miejscu, razem z nakładkami i przyrządami w osobnych oknach, a połączenie z telefonem i nagrywanie lotu trwają dalej.

## 3.12.2

- Android: pasek „Lot na żywo” nad zakładkami nie ucina już tekstu przy powiększonej czcionce systemowej. Rośnie razem z tekstem, a pusty wiersz z nazwą samolotu znika.
- Android: w menu warstw mapy jest nowa pozycja „Profil wysokości toru”. Po jej wyłączeniu tor jest zwykłą płaską linią na ziemi, bez linii w powietrzu, ściany i etykiet wysokości, a samolot leży na tej linii. Wybór zostaje zapamiętany.

## 3.12.1

- Windows, „Inny PC”: dziennik lotów jest wspólny. Drugi komputer nie nagrywa lotów sam, bo robi to komputer z symulatorem. Po połączeniu, co minutę i po każdej zmianie drugi komputer synchronizuje z nim dziennik, tak jak telefon: brakujące loty przechodzą w obie strony, a usunięte trafiają do kosza po obu stronach. Telefony podłączone do drugiego komputera synchronizują się z nim, więc wszystkie loty schodzą się w jednym dzienniku.

## 3.12.0

- Windows: OpenTakeoff działa też na drugim komputerze, bez symulatora. Wybierz źródło danych „Inny PC”, wpisz adres komputera z symulatorem i OpenTakeoff (np. 192.168.1.20 albo 192.168.1.20:47812) i raz podaj jego kod parowania. Drugi komputer dostaje przez Wi-Fi albo kabel pełne dane lotu: przyrządy, mapę, plan lotu, procedury i dziennik. Komendy i osie z niego, a także z telefonów podłączonych do niego, trafiają do symulatora. Po pierwszym parowaniu łączy się sam przy każdym uruchomieniu.
- Windows: okno aktualizacji nie pokazuje już opisu zmian z GitHuba. Aktualizacja działa jak dotąd.

## 3.11.0

- Mapy lotnisk na telefonie i na Windows: po przybliżeniu do lotniska widać płyty, pasy i drogi kołowania z oznaczeniami („A”, „B2”) jak na diagramie lotniska. Dla lotniska w pobliżu mapy program raz pobiera z OpenStreetMap (Overpass API, bez klucza) pełniejszy rysunek – terminale, hangary, stanowiska, bramki i miejsca oczekiwania przed pasem – i trzyma go na dysku przez 30 dni, więc potem działa też bez sieci. Na Windows warstwę włącza przycisk „Lotnisko” na wstążce, na telefonie pozycja „Mapa lotniska” w menu warstw.
- Tryb kołowania: gdy samolot jest na ziemi poniżej 40 kt, mapa (przy śledzeniu samolotu) sama przybliża się do lotniska i obraca zgodnie z kursem, a po starcie wraca do dawnego przybliżenia. Pasek na górze mapy pokazuje drogę pod samolotem, najbliższe skrzyżowanie z odległością („na A · dalej B2 za 120 m”), pas i miejsce oczekiwania przed samolotem – z czerwoną ramką, gdy pas jest tuż przed samolotem albo samolot na nim stoi.
- Trasa kołowania: wpisz drogi i cel („A B2 H 27”), sam pas („27”) albo stanowisko – sam cel daje najkrótszą trasę. Trasa podświetla się na mapie magentą, z kolejnymi drogami, długością, czasem przy 15 kt i czerwonym znacznikiem „HOLD SHORT” przed każdym przecinanym pasem; w trybie kołowania widać, ile zostało do celu. Pasy lotniska są pod ręką jako przyciski, a na telefonie stanowisko można też dotknąć na mapie. Na Windows panel „Kołowanie” jest z boku mapy, na telefonie pod przyciskiem trasy.
- Android: pierścienie 5, 10 i 20 NM wokół samolotu (menu warstw).

## 3.10.4

- Windows: gdy port 47810 jest zajęty albo zarezerwowany przez system (Hyper-V, WSL, Docker), serwer telefonów uruchamia się na jednym z kolejnych portów (47811–47819, w ostateczności dowolnym wolnym) zamiast nie działać wcale. Telefon sam dostaje właściwy port z ogłoszenia w sieci, a numer portu widać w programie.
- Android: ponowne łączenie po restarcie komputera używa portu z bieżącego ogłoszenia, a w polu ręcznego adresu można wpisać też „IP:port”.

## 3.10.3

- Android: aplikacja nie zamyka się już przy łączeniu z komputerem, na którym OpenTakeoff nie uruchomił serwera (port 47810 zajęty, np. przez drugą kopię programu). Taki komputer nie pojawia się na liście, a błędny adres kończy się komunikatem zamiast awarii.
- Windows: gdy port 47810 jest zajęty, program nie ogłasza się w sieci pod adresem, pod którym telefon i tak by się nie połączył.
- Ustawienia: przycisk „Postaw kawę” (buycoffee.to) do wsparcia rozwoju programu.
- Lotniska: trend pogody pokazuje sześć ostatnich depesz METAR – mieści się obok składowych wiatru także w oknie 1920 px.
- Narzędzia → Wiatr na pasie: tabela pasów nie rozjeżdża się po wysokości karty.
- Android: teksty o połączeniu mówią o OpenTakeoff na Windows zamiast dawnego OpenTakeoff Link.

## 3.10.2

- PFD Airbusa (Windows i Android): okno wysokości ma stałą szerokość na trzy cyfry setek jak w A320 – od 10 000 ft cyfry nie wychodzą już poza żółtą ramkę na taśmę. W PFD 787 i E190 setki nie zahaczają o ramkę.
- Wstążka: przyciski z menu (styl kabiny, osobne okna, podkład mapy, zestaw checklist) stoją równo z resztą zamiast nachodzić na pasek kart.
- Przewodnik pierwszego uruchomienia: przyciski Pomiń i Dalej nie wypadają poza okno.
- Lotniska: briefing mieści się obok mapy także w oknie 1920 px (kafelki, profil nieba, ostatnie godziny).
- Plan lotu: kolor odcinka trasy jako kropka przy punkcie, propozycje lotnisk zapasowych mieszczą się w wierszu (odległość i pas w podpowiedzi).
- Narzędzia → Wiatr na pasie: tabela pasów lotniska tuż pod polem ICAO zamiast na dole karty.
- Panel boczny: pełne etykiety planu lotu (np. TO DESTINATION).
- Lot pokazowy: samolot nazywa się „OpenTakeoff Sim A320” we wszystkich językach.

## 3.10.1

- Windows: angielski i hiszpański obejmują znów cały interfejs – wybór języka działał tylko dla części tekstów, a napisy kart, przycisków i paneli zostawały po polsku (albo w języku Windows zamiast wybranego w Ustawieniach).

## 3.10.0

- Mapy: każdą mapę w programie można obrócić – przeciągnięcie prawym przyciskiem (albo lewym z Ctrl) w bok obraca, w górę i w dół pochyla. Kompas przy przyciskach mapy pokazuje północ, a kliknięty obraca mapę z powrotem północą do góry. Samolot, siatka, wiatr, chorągiewki METAR, radiale i róże VOR obracają się razem z mapą.
- Mapy pochylone: kafelki podkładu już nie znikają – pamięć kafelków zatrzymuje te, które są na ekranie, pobierane są najpierw kafelki bieżącego widoku, puste miejsca od razu wypełnia ogólniejszy kafelek, a nieudane pobranie jest ponawiane.
- Plan lotu na pochylonej mapie (Plan lotu i Mapa) wisi na swojej wysokości, z półprzezroczystą ścianą do ziemi, cieniem trasy na gruncie i pionowymi kreskami przy punktach.
- Podpowiedzi ze skrótami w całym programie: po najechaniu na tekst ze skrótem lotniczym (ZFW, TOC, ETE, METAR, V1, FL230, ISA, VFR…) pojawia się jego wyjaśnienie, a przy kodzie ICAO – nazwa lotniska. Po polsku, angielsku i hiszpańsku.
- OFP SimBrief: wyrównane kolumny navlogu.

## 3.9.0

- Jedna mapa z pochylaniem zamiast osobnych widoków 2D i 3D – na wszystkich mapach programu (Mapa, Na żywo, Pulpit, Dziennik, Lotniska, Statystyki, Plan lotu). Pochyla się przeciąganiem w górę i w dół prawym przyciskiem myszy (albo lewym z Ctrl, do 60°) lub przyciskiem z górą (widok z góry ↔ 45°). Na pochylonej mapie działa przesuwanie, przybliżanie, klikanie i narzędzia; pierścienie odległości, zasięgi, siatka i róże VOR leżą na ziemi. Pochylanie można wyłączyć w Ustawieniach („Pochylanie map”) – wtedy mapy są tylko z góry.
- Usunięty dawny widok 3D z kamerami (za samolotem, swobodna, z góry, z kabiny, po orbicie) i przełącznik 2D/3D przy odtwarzaniu lotu w Dzienniku – lot odtwarza się na zwykłej mapie, którą też można pochylić.
- Plan lotu: profil pionowy z T/C i T/D rysuje wznoszenie do T/C, przelot i zniżanie od T/D zamiast skośnej linii między punktami, a znaczniki T/C i T/D leżą na linii profilu.
- Narzędzia: poprawione wyrównanie tekstu w dekoderze METAR.

## 3.8.0

- OFP SimBrief na karcie Plan lotu (przełącznik „Mapa i profil / OFP SimBrief”): znak wywoławczy, trasa i lotniska, czasy OUT/OFF/ON/IN z ETE i blokiem, przelot, prędkość, cost index, średni wiatr i odchyłka ISA; wagi ZFW/TOW/LDW na paskach wobec limitów z zapasem; paliwo bloku rozłożone na kołowanie, trasę, rezerwy, zapasowe, ETOPS i dodatkowe; profil trasy z etapami, chorągiewkami wiatru, paskiem temperatury (ISA) i paliwem na pokładzie; navlog z wiatrem, OAT, ISA, GS, czasem i paliwem; METAR/TAF lotnisk z OFP i plan lotu ATC; prędkości startu i lądowania z raportu TLR (gdy jest w OFP).
- OFP łączy się z resztą programu: „Do planu” przenosi trasę, lotnisko zapasowe i paliwo (spalanie, kołowanie, rezerwy, dodatkowe), kalkulatory osiągów biorą z OFP typ, masę, lotnisko, pas i pogodę („Z SimBrief”), prędkości TLR trafiają do checklisty, a briefing PDF dostaje wagi, paliwo i navlog SimBrief.
- Narzędzia: kalkulatory startu (V1, VR, V2, długość startu wobec TORA) i lądowania (VREF, VAPP, odległość i wymagana długość pasa wobec LDA) dla 16 typów samolotów, z pasem z bazy lotnisk, wysokością gęstościową, wiatrem na pasie i pasem mokrym; „Do checklisty” dopisuje prędkości przy pozycjach z prędkościami.
- Plan lotu: paliwo bez SimBriefa (kołowanie, trasa, rezerwa trasy, zapasowe, rezerwa końcowa, dodatkowe, minimum do startu, blok), TOC i TOD w podsumowaniu, propozycje lotnisk zapasowych blisko celu, briefing do druku i PDF (trasa, paliwo, punkty, lotniska z pasami i częstotliwościami, METAR i TAF) oraz NOTAM-y w wyszukiwarce FAA.
- PFD: przy nastrojonym ILS belki lokalizera i ścieżki mają pierwszeństwo przed odchyleniem od trasy GPS; panel zegarów Cessny ma wskaźnik VOR/ILS (CDI z belką ścieżki schodzenia i chorągiewkami TO/FR, NAV, GS).
- Przyrządy w osobnych oknach (PFD, ND, silniki, systemy, zegary) – np. na drugi monitor, z zapamiętanym miejscem i rozmiarem oraz opcją „zawsze na wierzchu”.
- Skróty klawiaturowe (F1 – lista): Ctrl+1…0 karty, Ctrl+PgDn/PgUp następna/poprzednia karta, Ctrl+R zapis lotu, Ctrl+M znacznik, Ctrl+P / Ctrl+Shift+P PFD i ND w oknie, spacja odhacza pozycję checklisty.
- Przewodnik pierwszego uruchomienia: symulator i źródło danych, parowanie telefonu, karty programu (później z okna pomocy F1).

## 3.7.1

- Windows: kod programu uporządkowany – karty w osobnych modułach (Na żywo, Dziennik, Statystyki, Lotniska, Narzędzia, polecenia), wstążka i pasek tytułu w osobnych plikach interfejsu. Działanie bez zmian.
- Testy programu na Windows (m.in. checklist, planu lotu i mapy) uruchamiane przy każdym wydaniu.
- Nowy plan rozwoju w docs/roadmap.md.

## 3.7.0

- Nowa karta Checklisty w programie na Windows – 11 zestawów checklist normalnych: Airbus A320/A330/A340 (FCOM), Boeing 737 NG/MAX, 777/787 (FCOM/QRH) i 717, King Air B200/350, Cessna 208 Caravan, Cessna 152 i 172S, Piper PA-28, Cirrus SR20/SR22 oraz Diamond DA40 NG (według POH, PFM i checklist operatorów), dobierane same do samolotu z symulatora albo wybierane ręcznie. Pozycje odhacza się kliknięciem albo przyciskiem Odhacz, a pozycje z warunkiem (hamulec postojowy, klapy, podwozie, spoilery, światła, silniki, transponder, wysokościomierz) odhacza symulator. Postęp każdej listy i całego zestawu, przejście do następnej listy, zmiana samolotu zaczyna wszystko od nowa.
- Własne checklisty jako pliki JSON w folderze danych programu: zastępują wbudowane albo dochodzą do listy, z dopasowaniem do samolotu po nazwie i warunkami odhaczania. „Kopia do edycji” zapisuje wbudowany zestaw jako wzór. Nowy wbudowany zestaw to sam plik w folderze desktop/app/checklists. Opis formatu: docs/checklists.md.

## 3.6.0

- Mapa: Direct To – kliknięcie celu na mapie albo lotniska na liście rysuje linię do celu, a panel pokazuje kurs z poprawką na wiatr, czas lotu, ETA, paliwo na przylocie i początek zniżania. Szybki wybór podkładu mapy (wg motywu, ciemny, jasny, OpenStreetMap, satelita).
- Mapa: nowe nakładki – zasięg na paliwie (także z rezerwą 45 min) i zasięg szybowania z obecnej wysokości, przedłużone osie pasów na 10 NM, granica dnia i nocy z czasu symulatora (ze zmierzchem i punktem podsłonecznym), siatka współrzędnych. W panelu samolotu wysokość Słońca i pora dnia.
- Widok 3D: kamera z kabiny (przechyla się i pochyla razem z samolotem, przeciąganiem można się rozglądać) i kamera po orbicie; niebo i teren zależne od pory dnia (zmierzch, noc z gwiazdami), ścieżki podejścia 3° z pasów pobliskich lotnisk i linia Direct To.
- Przyrządy: styl kabiny wybiera się z jednego dużego przycisku z menu (domyślnie Auto, z rozpoznanym samolotem).
- Dziennik: osobne grupy Import i Eksport na wstążce.
- Pole wyszukiwania na mapie nie wystaje już poza panel na węższym oknie.
- Android: usunięcie lotu w szczegółach lotu wymaga potwierdzenia (lot znika też z komputera przy synchronizacji).

## 3.5.0

- Nowa karta Plan lotu: lotniska, wysokość przelotowa, trasa wpisana tekstem, procedury SID, STAR i podejścia jak na stronach DEP/ARR w FMC, tabela punktów z edycją, mapa i profil pionowy. Dane nawigacyjne z plików X-Plane (także AIRAC z Navigraph), z MSFS na żywo albo z OurAirports i SimBrief; eksport planu do MSFS (.pln) i X-Plane (.fms).
- Briefing lotniska jak na tabletach EFB: diagram pasów z wiatrem i składowymi, profil nieba (chmury, poziom zamarzania, opady, widzialność), oś czasu TAF z kategoriami lotu, kafelki najważniejszych wartości i trend z ostatnich METAR-ów.
- Na żywo od nowa, jak stanowisko pilota: pasek lotu z osią etapów (kołowanie → lądowanie), zegary UTC, czasu lotu i ETA; PFD z paskiem trybów autopilota (FMA) i nastawami; mapa z odczytem kursu, trasa z postępem i profilem wysokości; lampki systemów i świateł, zegary silników jak na ekranie silników, paliwo w zbiornikach z zasięgiem i zapasem na celu, radia jak na panelu radiowym, róża wiatru z wiatrem czołowym i bocznym, ostrzeżenia STALL i OVERSPEED.
- Statystyki jak dziennik pilota: karta pilota ze stopniem i pagonem (od ucznia do szefa pilotów), sumy w rubrykach dziennika, wybór okresu (całość, 12 miesięcy, 30 dni, ten rok), kalendarz aktywności, czas w fazach lotu, lądowania (średnia ocena na zegarze, „masło”, przeciążenie, odbicia, odejście od osi, rozkład ocen, opadanie przy przyziemieniu, ostatnie lądowania), godzina startu, dzień tygodnia, najwyższy poziom lotu, tablica odlotów z trasami i lotniskami, hangar, rekordy jak karty pokładowe.
- Narzędzia jak komputer nawigacyjny: spis 15 narzędzi w grupach i obszar roboczy z wynikami na ciemnym wyświetlaczu, diagramami i tabelami. Nowe: wiatr dla wszystkich pasów lotniska z porywami i limitem wiatru bocznego, trasa po ortodromie między lotniskami, czas–prędkość–dystans, zakręt, ścieżka podejścia, gradient wznoszenia, atmosfera wzorcowa ISA, alfabet ICAO i kody transpondera. Przycisk „Z symulatora” wpisuje bieżące wartości.
- Start razem z symulatorem dla MSFS 2020 i 2024 (Steam i Microsoft Store) oraz X-Plane 11/12; stan symulatora i wybór źródła danych przy kontrolkach okna.
- Pulpit z planem SimBrief i profilem trasy (wysokość, planowane paliwo, T/C, T/D, samolot na żywo); plan SimBrief także w widoku 3D. Przyrządy z układem Parametry – wszystkie dane z symulatora w kartach. Odświeżony panel lotu, Lotniska i Ustawienia; na wąskim oknie cały interfejs zmniejsza się proporcjonalnie.
- Dane programu leżą obok programu, w folderze `data` (ustawienia, dziennik lotów, sparowane telefony, zrzuty ekranu, a w `data\cache` mapy, baza lotnisk i logi). Instalator nadaje prawo zapisu do tego folderu, odinstalowanie zostawia dziennik i ustawienia. Przy pierwszym uruchomieniu dane z dawnego miejsca (%APPDATA%\OpenTakeoff) są przenoszone automatycznie; gdy do folderu programu nie da się pisać, program dalej używa AppData.
- Aktualizacja instaluje się zawsze w folderze poprzedniej instalacji – także gdy instalator uruchomi się ręcznie albo z kopii programu spoza folderu instalacji.

## 3.4.2

- Kwadratowe ekrany silników i systemów jak w kabinie także dla Boeinga 737, Boeinga 787, Embraera E190 i ATR 72-600 (dotąd tylko Airbus). 737: kolumna N1, EGT, N2 i przepływu paliwa z okrągłymi zegarami jak w EIS oraz prawy ekran z okrągłym wskaźnikiem klap, światłami podwozia i paliwem w zbiornikach. 787: kolumna silników EICAS i prawa część z komunikatami, taśmą klap, podwoziem, trymem i paliwem. E190: zegary N1 i ITT z polami cyfrowymi, N2 i FF oraz dolna część EICAS (paliwo, podwozie, sloty/klapy, trym). ATR 72-600: EWD z TQ, NP, ITT, NH i FF oraz trym, klapy, podwozie, paliwo i komunikaty.
- Nowe dane z MSFS i X-Plane: moment obrotowy i obroty śmigła silników turbośmigłowych, paliwo w zbiornikach, hamulec postojowy i uzbrojenie spoilerów.
- Wydanie powstaje dopiero, gdy gotowe są oba pliki – APK i instalator Windows – więc najnowsza wersja zawsze ma oba do pobrania.

## 3.4.1

- Ekran silników Airbusa jak w A320: w układzie Kokpit, gdy jest miejsce, pod PFD i ND stoją dwa kwadratowe ekrany – E/WD (zegary N1 i EGT, N2 i przepływ paliwa cyfrowo, podpisy między silnikami, FOB, wskaźnik slotów i klap, pole komunikatów) i SD ze stroną WHEEL (spoilery, podwozie, trym, przeciążenie oraz dolny pasek SAT, UTC i FOB). W mniejszym oknie zostaje dotychczasowy pasek silników.

## 3.4.0

- Pogoda na mapie nawigacyjnej: radar opadów (RainViewer, odświeżany co 5 minut) i METAR-y lotnisk z widocznego obszaru – kółka w kolorze kategorii lotu (VFR, MVFR, IFR, LIFR) z chorągiewką wiatru, po kliknięciu stacji pełna depesza z rozkodowaniem w panelu bocznym; czas radaru i liczba stacji pod mapą.
- Osiągnięcia i wyzwania tygodnia na karcie Statystyki, liczone na komputerze z dziennika (bez kont): 19 osiągnięć z poziomami – loty, godziny, dystans, lądowania, „Jak po maśle”, seria dobrych lądowań, wiatr boczny, przyziemienie na osi i w strefie, krótki pas, kręgi, kraje, nocne loty i inne. Co tydzień dwa wyzwania: lądowanie na trudnym lotnisku (z przyciskiem briefingu) i zadanie z techniki lądowania. Powiadomienie o nowym poziomie.
- Odtwarzanie lotu w 3D w dzienniku: przełącznik 2D/3D, kamera za samolotem (przeciąganie obraca, kółko przybliża), płynny ruch między próbkami śladu i wybór prędkości ×10, ×60 albo ×300.

## 3.3.0

- Analiza lądowania w dzienniku: program zapisuje ostatnie 30 s przed przyziemieniem i 6 s po nim (co 200 ms). Widok pasa z góry ze śladem samolotu, punktem przyziemienia, oznakowaniem progu i strefy przyziemienia; widok z boku z wysokością nad pasem i ścieżką 3° do punktu celowania; wykresy prędkości pionowej, wysokości, prędkości, przeciążenia, przechylenia i pochylenia; wnioski: wysokość nad progiem, wyrównanie od 50 ft, spadek prędkości, stabilizacja podejścia, przechylenie nisko nad ziemią, punkt przyziemienia i zejście z osi na dobiegu. Przebieg można zapisać do CSV.
- Pasek do transmisji i karta lądowania jako strony dla OBS (źródło Przeglądarka, przezroczyste tło): działają także przy symulatorze w wyłącznym pełnym ekranie i bez przechwytywania okna. Ten sam wygląd i pola co nakładki; karta pokazuje się po przyziemieniu z wykresem prędkości pionowej z podejścia. Podgląd na stałe do ustawienia źródła, opcje w adresie (skala, krawędź, róg, zostawienie ostatniego lądowania) i dostęp z drugiego komputera w sieci lokalnej.
- Zrzuty ekranu przypięte do lotów: galeria zrzutów w szczegółach lotu, miejsca zrzutów na mapie lotu, przejście ze zrzutu do lotu w dzienniku.
- Eksport: kilka zaznaczonych lotów w jednym pliku GPX albo KML; „Mapa lotów” – cały dziennik w jednym KML do Google Earth, z lądowaniami i zrzutami ekranu (z podglądem obrazu); zrzuty także w KML pojedynczego lotu.
- Aktualizacje: okno z opisem zmian nowej wersji, „Zainstaluj teraz”, „Później” albo „Pomiń tę wersję”; sprawdzanie także co 6 godzin (program zwykle działa w zasobniku) i zapasowe sprawdzanie na GitHubie; włącznik w Ustawieniach.
- Wykres profilu lotu w dzienniku wypełnia całą szerokość (wcześniej był lekko ściśnięty do środka).
- Usunięty stary most X-Plane w Pythonie – X-Plane obsługuje sam program na Windows.

## 3.2.0

- X-Plane 11/12 w aplikacji na Windows: dane lotu, autopilot, radia, transponder, podwozie, klapy, światła, przepustnice, osie i hamulce z telefonu – przez wbudowany protokół UDP X-Plane, bez wtyczek. Osobny most w Pythonie (bridge-xplane) nie jest już potrzebny; jedna aplikacja obsługuje MSFS i X-Plane.
- Wybór źródła danych: Automatycznie (MSFS albo X-Plane – ten, który działa), MSFS, X-Plane albo tryb symulacji; adres komputera z X-Plane, gdy symulator działa na innym komputerze w sieci.
- Karta lądowania na ekranie symulatora: pokazuje się sama po przyziemieniu – ocena w pierścieniu, prędkość pionowa ze skalą od miękkiego do bardzo twardego, przeciążenie, prędkość, pas, odległość za progiem i od osi, odbicia, wiatr boczny i uwagi. Do wyboru ekran, miejsce (środek, góra, dół albo róg), trzy układy (pełna, kompaktowa, pasek), cztery wielkości, czas na ekranie, kolor, krycie tła, odstęp od krawędzi, każdy element osobno i przepuszczanie kliknięć. Karta nie zabiera symulatorowi klawiatury.
- Pasek do transmisji (stream) przy górnej albo dolnej krawędzi wybranego ekranu: 22 pola do wyboru i ułożenia (trasa, samolot, faza lotu, wysokość, prędkości, kurs, wiatr, paliwo, następny punkt, odległość do celu, autopilot, radio, czas UTC, czas lotu, ostatnie lądowanie, własny tekst), szerokość, wyrównanie, wielkość, tło, krycie, podpisy, logo i linia akcentu.
- Okno zawsze na wierzchu na wybranym ekranie: PFD, ND, oba naraz, duży odczyt lotu albo mapa z trasą.
- Import planu lotu z SimBrief (nazwa użytkownika albo Pilot ID): trasa na mapie, w panelu bocznym i na pasku do transmisji; na żywo następny punkt, odległość do celu i paliwo względem planu; lista punktów trasy z wysokością, wiatrem i paliwem.
- Zrzuty ekranu z miejscem samolotu: skrót działa też w symulatorze (F9–F12, Ctrl+Shift+S, Ctrl+F12), każdy zrzut zapamiętuje pozycję, wysokość, kurs, prędkość i najbliższe lotnisko; galeria, podgląd i miejsca zrzutów na mapie.
- Nowy Pulpit: plan lotu na pierwszym planie, mapa bieżącego lotu, ostatnie lądowanie, szybkie włączniki nakładek, ostatnie zrzuty, pogoda obserwowanych lotnisk i podsumowanie dziennika. Dziennik i statystyki w nowym kroju liczb, nagłówki sekcji bez wersalików.
- Pełne tłumaczenie wersji na Windows na angielski i hiszpański.

## 3.1.0

- OpenTakeoff na Windows w nowym wyglądzie, w układzie znanym z OpenAudioPower: karty w pasku tytułu okna, pod nimi jeden rząd narzędzi bieżącej karty, panel boczny i pasek stanu.
- Domyślny motyw AMOLED – czysta czerń, powierzchnie oddzielone cienkimi liniami; przy pierwszym uruchomieniu nowej wersji motyw przełącza się na AMOLED (inny można wybrać w Ustawieniach).
- Odczyt lotu w pasku narzędzi na każdej karcie: wysokość, prędkość przyrządowa i nad ziemią, prędkość pionowa i kurs; obok duży przycisk zapisu lotu.
- Panel boczny ze stanem lotu: samolot, faza lotu, wiatr, temperatura, QNH, paliwo, autopilot z nastawami, następny punkt trasy z postępem, radio, pogoda obserwowanych lotnisk, ostatnie loty i kod parowania telefonu. Ctrl+B albo przycisk w pasku stanu chowa panel; szerokość zmienia się przeciąganiem i jest zapamiętywana.
- Liczby lotu krojem B612 Mono (zaprojektowanym do kabin Airbusa), nagłówki krojem IBM Plex Sans Condensed.

## 3.0.0

- Nowy OpenTakeoff na Windows (Rust) zamiast OpenTakeoff Link – robi wszystko to co Link (most MSFS ↔ telefon, sparowane telefony działają dalej), a do tego ma własne funkcje. Instalator OpenTakeoff-Setup na redzikowski.com.
- Przyrządy jak w telefonie: PFD w sześciu stylach kabin (A320, 737, 787, ATR 72, E190, G1000), zegary analogowe (C172, R44, szybowiec), ND/MFD z zasięgiem, ARC/ROSE i pomocami nawigacyjnymi, ekran silników w stylu ECAM/EICAS.
- Mapa nawigacyjna: VOR, NDB i lotniska, róże VOR z radialami, róża kursowa na samolocie, pierścienie odległości, przewidywana ścieżka na 1, 2 i 5 minut, narzędzie radiali z przechwyceniem i poprawką na wiatr, pomiar odległości i namiaru.
- Widok 3D: podkład mapy albo satelita w perspektywie, ścieżka lotu z kurtyną do ziemi, model samolotu, pasy, róża kompasu; kamera za samolotem, swobodna albo z góry.
- Dziennik lotów na komputerze z synchronizacją z telefonem w obie strony (bez dubli), statystyki, eksport GPX/KML/CSV, briefing lotnisk z pogodą i procedurami.
- Motywy: AMOLED, grafitowy, jasny, granatowy, nocny kokpit i sepia; karty w górnym pasku okna.
- Aplikacja: przycisk synchronizacji dziennika z komputerem i automatyczna synchronizacja po połączeniu.

## 2.8.1

- Ikona aplikacji bez tła: na ekranie głównym widać sam kolorowy emblemat, spójnie z trybem „Bez tła” w OpenDesktop.

## 2.8.0

- Nowy język: hiszpański, w aplikacji i w OpenTakeoff Link (Windows). Teksty są teraz w osobnych plikach językowych.
- OpenTakeoff Link: wybór języka w oknie (polski, angielski, hiszpański); domyślnie język Windows. Naprawiona zwinięta lista połączonych telefonów.
- Most dla X-Plane 11/12 napisany od nowa: łączy się z aplikacją, przesyła dane lotu i przyjmuje komendy.
- Zapowiedzi głosowe: naprawione „Positive rate”, usunięte V1, Rotate i Minimums, zapowiedzi zawsze po angielsku.
- Poprawna liczba mnoga i format liczb zgodny z językiem aplikacji.

## 2.7.0

- OpenTakeoff Link (Windows): zgłoszenia z okna programu i z menu w zasobniku.
- Zgłaszanie błędów i sugestii: nowa pozycja „Zgłoś błąd lub sugestię” – opis trafia prosto do autora przez redzikowski.com, e-mail jest opcjonalny.
- Po nieoczekiwanym zamknięciu aplikacja przy następnym uruchomieniu proponuje wysłanie raportu o błędzie – tylko za zgodą użytkownika.

## 2.6.7

- Bez żadnych wzmianek o GitHubie w aplikacji: nowy adres serwera aktualizacji, komunikaty błędów bez nazw zewnętrznych serwerów.

## 2.6.6

- Komunikat o nowej wersji bez listy zmian, linków i informacji, skąd pobierana jest aktualizacja.

## 2.6.5 — Sterowanie bez przerw przy zmianie zakładki

- Pływający przycisk sterowania: przytrzymany steruje dalej podczas przełączania zakładek, także na ekran Lot i z niego.
  Na zakładce, na której przycisku normalnie nie ma, znika dopiero po puszczeniu.
- Nowy dolny pasek zakładek (wybrana w kolorze przewodnim) i adres kontaktowy przy informacjach o autorze.

## 2.6.4 — Kamera: przełącznik widoku i rozglądanie w bieżącym widoku

- Kokpit: przycisk przełączania widoku kabina ↔ widok zewnętrzny (z innych kamer, np. drona, wraca do kabiny).
- Rozglądanie się działa w widoku, który jest w symulatorze, i nie zmienia kamery — koniec z wpadaniem
  w kamerę 6DOF / drona i z utykaniem w niej po puszczeniu przycisku. OpenTakeoff Link obraca kamerę tak jak mysz
  z prawym przyciskiem; okno MSFS musi być aktywne. Po puszczeniu kamera wraca dokładnie na wprost.
- Gdy rozglądanie jest niemożliwe (okno MSFS nieaktywne, MSFS uruchomiony jako administrator), telefon mówi dlaczego.
- OpenTakeoff Link: ustawienie „Czułość rozglądania z telefonu”; przycisk myszy nigdy nie zostaje wciśnięty
  (rozłączenie, zmiana okna, zamknięcie programu).

## 2.6.3

- Dopasowane kolorystycznie tła ikon aplikacji i spójne zasoby graficzne.

## 2.6.2 — Mapa, zapis lotu w tle i radio

- Zapis lotu nie przerywa się po zablokowaniu telefonu: chwilowe zerwanie Wi-Fi nie kończy już nagrania
  ani usługi w tle, a lot czeka do 10 min na powrót połączenia.
- „Wstecz” na pierwszym ekranie w trakcie połączenia z symulatorem przenosi aplikację do tła zamiast ją zamykać.
- Mapa: radiale, róża kursów, warstwy, śledzenie i kadr zostają po powrocie na mapę w tym samym locie.
- Mapa: przy obrysie róży kursów wokół samolotu jej zasięg w NM.
- Radio A320 i 737: pokrętło NAV nie gubi kroków 50 kHz (połówki), okienko STBY od razu pokazuje
  ustawioną częstotliwość; poprawne przejście na końcach pasma.

## 2.6.1

- Sprawdzanie i pobieranie aktualizacji przez redzikowski.com.

## 2.6.0 — Odtworzenie lotu i analiza pilotażu

- Dziennik: odtworzenie lotu — mapa z samolotem, odczyty w wybranej chwili, suwak i odtwarzanie ×10/×30/×120,
  wykresy wysokości, prędkości, V/S, przechylenia i pochylenia zsynchronizowane z kursorem, lista zdarzeń.
- Znaczniki: przycisk z flagą w kokpicie podczas zapisu, dodawanie, edycja i usuwanie znaczników w odtworzeniu.
- Analiza: podejście (stabilizacja, bramki 1000/500 ft, kąt ścieżki, rozrzut prędkości), płynność prowadzenia,
  realizacja ćwiczenia (krąg, touch and go, przelot, podejście precyzyjne), porównanie z poprzednim lotem.
- Raport instruktorski do udostępnienia.
- Statystyki dziennika: średnia ocena podejścia, płynność z tendencją, zestawienie samolotów.
- Zapis toru obejmuje przechylenie, pochylenie, wysokość nad terenem, przeciążenie i stan na ziemi.

## 2.5.3

- Nowa strona aplikacji z opisem funkcji.
- Jednolita informacja o autorze (Adam Rędzikowski · redzikowski.com) i przycisk „Postaw kawę”.
- Usunięte odnośniki do repozytorium z interfejsu.

## 2.5.2 — Simpler About section

- About: no update-status badge next to the version and no GitHub link; the version, updates, "Buy me a coffee"
  and the author link remain.

## 2.5.1 — Look around in every view, cleaner About, English landing reports

- Camera: the cockpit / external / drone buttons are gone (MSFS 2024 often ignored them); one look-around button
  remains and works in every view — in the cockpit the pilot's head turns, in external, drone and other views the
  camera circles the aircraft. After letting go the camera returns to the view it started from, also when MSFS gets
  stuck in its free camera (it leaves through the drone view if needed). A short tap explains how it works.
- Settings: "About" and "Updates" are one section — version with update status, the update action, and clear links
  to "Buy me a coffee", the author and GitHub releases.
- Landing grade and notes are shown in the current app language, also for flights recorded before switching it.
- Google Drive sync removed from the app (it was never enabled); sync messages no longer appear anywhere.

## 2.5.0 — Heading rose and radials on the map, much richer Progress, background recording

- Map: heading rose on the aircraft (compass button) — magnetic card with 5°/10°/30° ticks, heading line with an HDG
  readout, green track marker, cyan autopilot HDG bug and a magenta pointer to the reference point; it keeps the same
  size on screen at every zoom.
- Map: radials from any point (target button, a long press on the map, or "Radials" on an airport card). The point snaps
  to the nearest airport, navaid or flight-plan waypoint and gets its own compass rose; the card shows the radial the
  aircraft is on (QDR), the course to the point (QDM), distance and time. Pick a radial by tapping the map, with
  ±1/±10 or "current radial", as IN or OUT: the radial is drawn with direction arrows and the card gives the course on
  the radial, cross-track distance and the heading to fly with the intercept angle and wind correction. Without the
  simulator the radial is measured from the map centre (+).
- Map: the 3D track is a smooth ramp — altitude between track points is interpolated in small steps and neighbouring
  segments share edges, so there are no stairs or gaps in turns; the geometry is built off the UI thread.
- Progress tab: flight phase and route progress bar, then grouped Route (next waypoint with ETE/ETA, bearing and DTK,
  cross-track, waypoint count, arrival, top of descent with time, 3° descent rate), Flight (time since takeoff, distance
  flown, average speed, max altitude/GS/V/S, sim time, last touchdown), Speed (IAS/Mach, TAS, head/tailwind and
  crosswind, V/S and FPA, margins to VMO and VS1), Altitude (MSL, RA/AGL, terrain, AP altitude with time to reach,
  pressure and density altitude, minimums), Direction (heading, track, drift, variation, HDG bug turn, pitch/bank,
  turn rate, g and AoA), Atmosphere (wind, OAT with ISA deviation, TAT, QNH), Fuel (on board, used, flow per engine,
  endurance and range, fuel and reserve at destination, kg/NM, average burn) and Navigation (position, nearest
  airport with bearing and time, NAV1/NAV2, COM1, transponder).
- Flight recording no longer stops when the app goes to the home screen or the screen turns off: while connected to
  the simulator a foreground service keeps the Link connection, Wi-Fi and CPU awake, with a notification showing
  whether the track is being recorded.
- The floating control button stays in the same place on screen in every tab, card and view: one position for the
  whole app (a fraction of the window), shared live between views; older per-view positions start from the flight view's.

## 2.4.0 — Boeing 787 cockpit panels

- 787 MCP: F/D, A/P, A/T ARM, CLB/CON, A/T, IAS ( ) MACH with the IAS/MACH changeover, LNAV, FLCH, HDG ( ) TRK with the
  bank-limit ring (tap the knob for HDG SEL) and HOLD, V/S ( ) FPA wheel and V/S, ALTITUDE with HOLD, LOC and APP, and the
  A/P DISENGAGE bar; one row on tablets and foldables, three tiers on phones.
- TCP-style radio: VHF L/R, NAV RAD L/R and XPDR pages, values typed into the scratchpad and inserted next to the standby
  line, transfer keys, transponder modes and IDENT.
- Systems: exterior lights, gear lever with the EICAS-style GEAR box, flaps UP–30, speed brake with ARMED, parking brake
  with the wheel brake axis, stab trim.
- 787 EICAS: TAT, N1 and EGT dials, N2 and FF, gear, flaps, stab trim and fuel, above the thrust levers.

## 2.3.3 — Smaller engine displays

- Engines tab: the EICAS / ECAM engine display is the same size as the ND on wide screens (centred), instead of filling
  the full width; phones are unchanged.

## 2.3.2 — Aircraft scales with the map

- The aircraft on the map (3D and the ground symbol) is smaller when zoomed out and grows with the map when zoomed in,
  close to its real size at an airport, instead of covering the apron.

## 2.3.1 — MSFS 2024 camera fixes, narrower 737 and E190 panels

- Looking around (hold a camera button) now pivots from the pilot's eye instead of placing the camera in front of the
  aircraft, works from the cockpit view, and returns to the normal cockpit once after release instead of flipping views
  every time the view passes through centre.
- Camera buttons: tapping the current view does nothing; leaving the look-around camera goes straight to the chosen view,
  VIEW_MODE is only used between cockpit and external views, and the Link waits longer for MSFS 2024 to switch.
- 737 MCP fits in one row from 680 dp (a denser layout with narrower keys and digits), the E190 guidance panel from 520 dp,
  so foldables and tablets get the single-row cockpit layout.

## 2.3.0 — E190 cockpit panels, map wall, Tools screen polish

- E190 (Primus Epic): guidance panel (FD, NAV, APP, HDG SEL with PUSH SYNC, AP, YD, A/T, SPEED with FLCH, ALT SEL with ALT,
  V/S wheel), MCDU-style RADIO page with COM/NAV and XPDR plus a 0–7 keypad, external lights, gear, flaps 0–5/FULL,
  speed brake axis, EMER/PRKG BRAKE with the wheel brake axis, pitch trim, and an E-Jet EICAS (N1, ITT, N2, FF, fuel, gear, flaps, trim).
- Map: a translucent wall joins the ground track with the 3D line at flight altitude; the compass moved to the bottom-right corner.

- Tools look like the rest of the app: 10 dp panels, active tool marked with a lighter background, accent outline and dot
  (no inverted block), tablet list inside a panel, same margins and content width as Settings, monospaced number fields,
  divided result rows in the unit converter and METAR decoder.

## 2.2.0 (not released: build failed; shipped in 2.3.0) — Boeing 737 cockpit panels, cockpit-style FCU and MCP, brakes in Systems

- 737: MCP (A/T ARM and F/D switches, IAS/MACH, HEADING, ALTITUDE, VERT SPEED wheel, N1, SPEED, LVL CHG, HDG SEL, LNAV,
  VOR LOC, APP, ALT HLD, V/S, CMD A, DISENGAGE); VHF/NAV radio panel; ATC panel with per-digit setting and STBY / ALT RPTG OFF / XPNDR;
  overhead lights, gear with three lights, flaps UP–40, stab trim; EICAS with N1/EGT/N2 dials, FF and fuel quantity.
- A320 FCU redrawn like the real panel: dark plate, black display strip with orange digits, and each knob shaped like its
  counterpart (SPD, HDG with the triangle, ALT with the 100/1000 step selector, V/S); tablets get one row as in the cockpit,
  phones two tiers (SPD/HDG, then ALT/V/S).
- 737 MCP redrawn the same way: windows with IAS/MACH, HDG/TRK and V/S/FPA captions, distinct IAS, HEADING (bank-angle ring)
  and ALTITUDE knobs, a vertical V/S wheel rolled with a finger, A/P ENGAGE and DISENGAGE; one row on wide tablets, three tiers on phones.
- Speed brake and wheel brake axes moved from Controls to Systems in every profile: arm key next to the speed brake axis,
  small parking brake key next to the wheel brake axis.

## 2.1.0 — One profile per display set, A320 cockpit panels

- Nine aircraft profiles, one per display set (A320, 737, 787, ATR 72, E190, G1000, C172, R44, glider); each has its own
  autopilot layout, radios, systems, lights and engine levers. Saved AIRBUS/BOEING choices carry over to A320/737.
- A320: FCU with SPD/HDG/ALT/V/S windows, knobs and PUSH/PULL; RMP; ATC panel with 0–7 keypad and STBY/AUTO/ON;
  EXT LT, gear, flaps CONF, speed brake and pitch trim; E/WD engine display. Only controls the simulator accepts are shown.
- Engines page: one thrust lever per engine (new Link commands `THROTTLE1_SET`…`THROTTLE4_SET`, lever position in `engines[n].throttlePct`);
  the shared lever next to the PFD/MFD still sets all engines.
- The long profile bar above the autopilot panel is gone; the profile is picked from the small round button next to checklists.

## 2.0.0 — Aircraft-matched displays (from OpenPFD)

- Versioning: releases are now cut from `vX.Y.Z` tags instead of every push to `main`; the app and Link carry the tag version.
  Apps on 1.10.x cannot detect 2.0.0 automatically — install it once by hand from the release page.

- PFD and ND/MFD now match the aircraft: Airbus A320, Boeing 737, 787, ATR 72, Embraer E190, Garmin G1000 (with SVT terrain),
  analog six-pack (3 per row), R44 and glider panels. The aircraft profile picked in the cockpit menu drives the displays too.
- Displays use full simulator data from the new Link `avionics` block: baro/STD, FMA modes, MCP/FCU bugs, flight director,
  ILS/VOR/GPS deviation, DME, markers, minimums, speed limits, gyro instrument readings, radios and transponder.
- Separate speed brake and wheel brake axes (wheel brakes on the ground only; L2/R2 on a gamepad).
- Cockpit: header removed; recording, camera, checklists and the aircraft menu sit next to the panel tabs.
- Camera switching falls back to VIEW_MODE when MSFS ignores CAMERA STATE.
- Live flight strip above other tabs (tap to open the cockpit); collapsible tab rail on tablets.
- 3D map: thin flight-path line at altitude instead of the curtain, and the aircraft drawn at its altitude.
- Logbook: every landing in a flight (touch-and-go, multi-airport) is scored separately.
- Removed route planning (plan editor, map planning, typed routes, saved routes, import/export) and SimBrief;
  the flight plan now comes from the simulator GPS (next/previous waypoint positions added to the Link `avionics.gps` block).
- Map: compact button group, simpler top bar; the bottom value bar is gone (the live flight strip shows the same).

## next CI release — Transparent application icon

- Use the transparent application mark in launcher, splash and existing branding surfaces.
- Preserve alpha in legacy and adaptive Android icons; refresh themed icon resources.

