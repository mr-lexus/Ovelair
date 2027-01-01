package dev.accoverlay.mobile

import android.net.Uri
import com.journeyapps.barcodescanner.ScanOptions

internal object PairQr {
    fun options() = ScanOptions().setDesiredBarcodeFormats(ScanOptions.QR_CODE)
        .setBeepEnabled(false).setOrientationLocked(false).setPrompt("Ovelair")

    fun parse(text: String): String? {
        val uri = Uri.parse(text)
        if (uri.scheme != "ovelair" || uri.host != "connect") return null
        val host = uri.getQueryParameter("host") ?: return null
        val pin = uri.getQueryParameter("pin") ?: return null
        if (!host.matches(Regex("[0-9.]{7,15}")) || !pin.matches(Regex("[0-9a-f]{64}"))) return null
        return text
    }
}
