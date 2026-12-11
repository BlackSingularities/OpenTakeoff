package com.freemetar.app.domain

/** Panel autopilota jak w danej kabinie; NONE — samolot bez autopilota (śmigłowiec R44, szybowiec). */
enum class AutopilotKind { FCU, MCP, MCP_787, ATR_FGCP, PRIMUS, GFC700, KAP140, NONE }

/** Dźwignie inne niż moc — ustawiane naraz dla wszystkich silników. */
enum class Lever { PROP, MIXTURE, CONDITION }

enum class Light { BEACON, STROBE, NAV, LANDING, TAXI, LOGO, WING, PANEL, CABIN }

/**
 * Profil samolotu = jeden zestaw wyświetlaczy (PFD i ND/MFD) i wszystko, co do niego pasuje w kabinie:
 * autopilot, radia, systemy, liczba silników i dźwignie. Jeden profil na każdy styl wyświetlaczy.
 */
enum class AircraftProfile(
    private val labelOf: () -> String,
    val short: String,
    val autopilot: AutopilotKind,
    /** Liczba silników, gdy symulator jej nie podaje. */
    val engines: Int,
    val jet: Boolean,
    val levers: List<Lever>,
    /** Zapadki dźwigni mocy (0–100 %) z podpisami. */
    val detents: List<Pair<Int, String>>,
    val hasAutothrottle: Boolean,
    val hasReverser: Boolean,
    /** Spoilery / hamulce aerodynamiczne. */
    val hasSpoilers: Boolean,
    val retractableGear: Boolean,
    val hasFlaps: Boolean,
    val hasTrim: Boolean,
    val com2: Boolean,
    val nav: Boolean,
    val nav2: Boolean,
    val lights: List<Light>,
) {
    A320({ "Airbus A320" }, "A320", AutopilotKind.FCU, 2, true, emptyList(),
        listOf(0 to "IDLE", 70 to "CL", 86 to "FLX", 100 to "TOGA"), true, true, true, true, true, true, true, true, true, Light.entries),
    B737({ "Boeing 737" }, "737", AutopilotKind.MCP, 2, true, emptyList(),
        listOf(0 to "IDLE", 100 to "MAX"), true, true, true, true, true, true, true, true, true, Light.entries),
    B787({ "Boeing 787" }, "787", AutopilotKind.MCP_787, 2, true, emptyList(),
        listOf(0 to "IDLE", 100 to "MAX"), true, true, true, true, true, true, true, true, true, Light.entries),
    ATR72({ "ATR 72" }, "ATR", AutopilotKind.ATR_FGCP, 2, false, listOf(Lever.CONDITION),
        listOf(0 to "FI", 72 to "CLB", 86 to "MCT", 100 to "RAMP"), false, true, false, true, true, true, true, true, true, Light.entries - Light.CABIN),
    E190({ "Embraer E190" }, "E190", AutopilotKind.PRIMUS, 2, true, emptyList(),
        listOf(0 to "IDLE", 75 to "CLB", 100 to "TOGA"), true, true, true, true, true, true, true, true, true, Light.entries),
    G1000({ loc("aircraft_profile.garmin_g1000_glass_cockpit") }, "G1000", AutopilotKind.GFC700, 1, false, listOf(Lever.PROP, Lever.MIXTURE),
        listOf(0 to "IDLE", 100 to "FULL"), false, false, false, true, true, true, true, true, true,
        listOf(Light.BEACON, Light.STROBE, Light.NAV, Light.LANDING, Light.TAXI, Light.PANEL, Light.CABIN)),
    C172({ loc("aircraft_profile.cessna_172_analog_gauges") }, "C172", AutopilotKind.KAP140, 1, false, listOf(Lever.MIXTURE),
        listOf(0 to "IDLE", 100 to "FULL"), false, false, false, false, true, true, true, true, true,
        listOf(Light.BEACON, Light.STROBE, Light.NAV, Light.LANDING, Light.TAXI, Light.PANEL)),
    R44({ loc("aircraft_profile.helicopter_r44") }, "R44", AutopilotKind.NONE, 1, false, listOf(Lever.MIXTURE),
        listOf(0 to "IDLE", 100 to "FULL"), false, false, false, false, false, false, true, true, false,
        listOf(Light.BEACON, Light.STROBE, Light.NAV, Light.LANDING, Light.PANEL)),
    GLIDER({ loc("aircraft_profile.glider") }, "GLD", AutopilotKind.NONE, 0, false, emptyList(),
        emptyList(), false, false, true, false, true, true, false, false, false, listOf(Light.NAV)),
    ;

    /** Nazwa w bieżącym języku (lambda, bo enum powstaje raz). */
    val label: String get() = labelOf()

    /** Czy jest dźwignia mocy (szybowiec jej nie ma). */
    val hasThrottle get() = engines > 0

    companion object {
        private val airbus = Regex("""\b(airbus|a3[0-9]{2}|a2[0-9]{2}|a220|a[23][0-9]n|a3[0-9]x|fenix|fnx|fbw|flybywire|headwind|fslabs|toliss|synaptic|bcs[13]|beluga)""", RegexOption.IGNORE_CASE)
        private val heavyBoeing = Regex("""\b(b?78[789]|b?77[0-9w]|b?74[0-9]|b?76[0-9]|b?75[0-9]|dreamliner|queen of the skies)""", RegexOption.IGNORE_CASE)
        private val boeing = Regex("""\b(boeing|b?7[0-9]7|b73[0-9]|b3[789]m|pmdg|ifly|zibo|md-?11|md-?[89][0-9]|maddog|dc-?(9|10)|tfdi)""", RegexOption.IGNORE_CASE)
        private val atr = Regex("""\b(atr\s?-?\s?[47]2|at7[0-9]|at4[0-9]|q400|dash ?8|dhc-?8|dh8[a-d]|saab ?340|sf-?34|jetstream ?[34]1|fokker ?50|an-?24|an-?26|atp\b|l-?410|let ?410|twin otter|dhc-?6|shorts? ?3[36]0|beech ?1900|b1900)""", RegexOption.IGNORE_CASE)
        private val primus = Regex("""\b(e-?1[79]0|e-?1[79]5|e-?jets?|erj|emb-?1|embraer|crj|bae ?-?146|146-[123]00|avro ?rj|rj-?(70|85|100)|fokker|f-?(28|70|100)\b|citation|cj[1-4]\b|longitude|latitude|phenom|praetor|legacy|challenger|gulfstream|falcon|learjet|global ?[5-8])""", RegexOption.IGNORE_CASE)
        private val glider = Regex("""\b(glider|szybowiec|ask ?2[1-3]|as ?33|ls ?[1468]|discus|dg-?[0-9]{3}|arcus|duo|ventus|nimbus|swift s1|astir|jantar|pirat|bocian|puchacz|junior|grob 10[23]|taurus|jonker|js-?[13]\b)""", RegexOption.IGNORE_CASE)
        /** Samoloty z zegarami analogowymi w MSFS (bez szklanego kokpitu). */
        private val classic = Regex("""\b(classic|steam|analog|c150|cessna 150|c152|cessna 152|c140|c170|c180|c185|cub|j-?3|super cub|citabria|decathlon|extra ?330|cap ?10|zlin|savage|husky|aviat|pitts|dr1|dr400|robin|stearman|spitfire|p-?51|vl3|icon a5|wilga|an-?2\b|arrow|warrior|cherokee|tomahawk|bonanza v35|bulldog|chipmunk|tiger moth|dc-?3|c-?47|comanche|stinson|beaver|dhc-?2)""", RegexOption.IGNORE_CASE)

        /**
         * Wybór z danych Link: śmigłowiec i szybowiec po kategorii, potem typ rozpoznany po nazwie,
         * na końcu kategoria i typ silnika. Bez danych — G1000 jako najczęstszy kokpit GA.
         */
        fun detect(title: String?, atcModel: String?, atcType: String?, category: String?, engineType: String?): AircraftProfile {
            val text = listOfNotNull(title, atcModel, atcType).joinToString(" ")
            return when {
                category == "helicopter" || engineType == "helicopter" -> R44
                glider.containsMatchIn(text) || (engineType == "none" && category == "ga") -> GLIDER
                airbus.containsMatchIn(text) -> A320
                heavyBoeing.containsMatchIn(text) -> B787
                boeing.containsMatchIn(text) -> B737
                atr.containsMatchIn(text) -> ATR72
                primus.containsMatchIn(text) -> E190
                category == "airliner" -> if (engineType == "turboprop") ATR72 else A320
                classic.containsMatchIn(text) -> C172
                else -> G1000
            }
        }

        /** Zapisany wybór; nazwy dawnych profili (AIRBUS, BOEING) przechodzą na nowe, pozostałe na automat. */
        fun fromName(name: String?): AircraftProfile? = when (name) {
            "AIRBUS" -> A320
            "BOEING" -> B737
            else -> entries.firstOrNull { it.name == name }
        }
    }
}
