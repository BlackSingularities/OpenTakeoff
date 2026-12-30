package com.freemetar.app.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class OnlineTrafficTest {
    @Test
    fun vatsimFeed() {
        val t = OnlineTraffic.parseVatsim("""{"general":{"version":3},
            "pilots":[
              {"cid":1,"name":"X","callsign":"LOT3EK","latitude":52.1,"longitude":20.9,"altitude":35000,"groundspeed":180,"heading":330,
               "flight_plan":{"aircraft_short":"B738","departure":"EPKK","arrival":"EPWA"}},
              {"callsign":"SPABC","latitude":50.0,"longitude":19.0,"altitude":1234,"groundspeed":90,"heading":10,"flight_plan":null},
              {"callsign":"NOPOS","latitude":0,"longitude":0,"altitude":0,"groundspeed":0,"heading":0}],
            "controllers":[
              {"callsign":"EPWA_TWR","frequency":"118.305","facility":4,"text_atis":["Witam"]},
              {"callsign":"LAX_1_GND","frequency":"121.750","facility":3,"text_atis":null},
              {"callsign":"EPWW_CTR","frequency":"125.450","facility":6,"text_atis":null},
              {"callsign":"XX_OBS","frequency":"199.998","facility":0,"text_atis":null},
              {"callsign":"EPKK_APP","frequency":"199.998","facility":5,"text_atis":null}],
            "atis":[{"callsign":"EPWA_ATIS","frequency":"120.455","facility":4,"atis_code":"K","text_atis":["EPWA INFO K","RWY 33"]}]}""")
        assertEquals(listOf("LOT3EK", "SPABC"), t.pilots.map { it.callsign })
        assertEquals("B738 EPKK EPWA FL350", t.pilots[0].run { "$aircraft $dep $arr $levelText" })
        assertEquals("1200 ft", t.pilots[1].levelText)
        assertEquals(listOf("EPWA" to "TWR", "KLAX" to "GND", "EPWA" to "ATIS"), t.stations.map { it.airport to it.position })
        assertEquals("", t.stations[0].atis)
        assertEquals("K EPWA INFO K RWY 33", t.stations[2].run { "$atisCode $atis" })
    }

    @Test
    fun ivaoFeed() {
        val t = OnlineTraffic.parseIvao("""{"clients":{
            "pilots":[
              {"id":1,"callsign":"RYR1","flightPlan":{"aircraftId":"B738","departureId":"EPMO","arrivalId":null},
               "lastTrack":{"latitude":52.5,"longitude":20.6,"altitude":12000,"groundSpeed":310,"heading":200,"onGround":false}},
              {"id":2,"callsign":"NOTRACK","flightPlan":null,"lastTrack":null}],
            "atcs":[{"callsign":"EPKK_TWR","atcSession":{"frequency":123.25,"position":"TWR"},"atis":{"lines":["Balice","info B"],"revision":"B"}},
                    {"callsign":"EPGD_TWR","atcSession":{"frequency":118.1,"position":"TWR"},"atis":null}]}}""")
        assertEquals("RYR1", t.pilots.single().callsign)
        assertEquals(310, t.pilots.single().gsKt)
        assertEquals("B Balice info B", t.stations[0].run { "$atisCode $atis" })
        assertEquals("EPGD", t.stations[1].airport)
    }

    @Test
    fun brokenFeedThrows() {
        assertThrows(Exception::class.java) { OnlineTraffic.parseVatsim("<html>") }
        assertThrows(Exception::class.java) { OnlineTraffic.parseIvao("{}") }
    }
}
