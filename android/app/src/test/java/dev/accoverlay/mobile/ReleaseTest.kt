package dev.accoverlay.mobile

import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class ReleaseTest {
    private val manifest = JSONObject().put("platform","android").put("channel","beta")
        .put("version","0.3.0-beta.2").put("tag","0.7.0-beta.2")
        .put("versionCode",5).put("package","dev.accoverlay.mobile")
        .put("url","https://github.com/mr-lexus/Ovelair/releases/download/v0.7.0-beta.2/Ovelair-Mobile-0.3.0-beta.2.apk")
        .put("sha256","1".repeat(64)).put("bytes",1500000)

    @Test fun versionCodesPreventRepeatsAndDowngrades() {
        assertEquals(5,Release.parse(manifest,"beta",4)?.code)
        assertNull(Release.parse(manifest,"beta",5))
        assertNull(Release.parse(manifest,"beta",6))
    }

    @Test fun rejectOtherPackagesChannelsInvalidFilesAndForeignHosts() {
        for ((key,value) in mapOf("package" to "other", "channel" to "stable",
            "bytes" to 0, "sha256" to "abcd", "url" to "https://example.com/a.apk",
            "tag" to "../bad", "version" to "0.3.0")) {
            assertThrows(IllegalArgumentException::class.java) {
                Release.parse(manifest.copyJson().put(key,value),"beta",4)
            }
        }
    }
}
