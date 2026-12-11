package com.freemetar.app.domain

/**
 * Wykrywa moment zapowiedzi „Retard”: ostatnie stopy przed przyziemieniem. Liczy się przejście przez
 * próg wysokości, a nie różnica dwóch odczytów — dane przychodzą ok. 10 razy na sekundę, więc między
 * kolejnymi odczytami samolot opada najwyżej o stopę–dwie. Gdy symulator mierzy wysokość od środka
 * samolotu i próg nigdy nie zostanie przekroczony, zapowiedź pada przy przyziemieniu.
 */
class RetardDetector {
    private var armed = false
    private var lastAgl: Double? = null

    /** Zwraca true dokładnie raz na podejście. */
    fun update(onGround: Boolean?, agl: Double?): Boolean {
        val last = lastAgl
        if (agl != null) lastAgl = agl
        if (onGround == null) return false
        if (onGround) {
            val fire = armed
            armed = false
            return fire
        }
        if (agl == null) return false
        if (agl > ARM_FT) armed = true
        if (armed && agl <= CALL_FT && last != null && agl < last) {
            armed = false
            return true
        }
        return false
    }

    private companion object {
        /** Uzbrojenie dopiero na podejściu — odbicie od pasa nie powtórzy zapowiedzi. */
        const val ARM_FT = 50.0
        const val CALL_FT = 8.0
    }
}
