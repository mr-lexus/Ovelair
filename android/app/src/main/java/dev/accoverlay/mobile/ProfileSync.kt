package dev.accoverlay.mobile

import org.json.JSONArray
import org.json.JSONObject

/**
 * The PC owns the revision. Keep a separate local copy until the PC acknowledges
 * its contents. A reconnect or a competing edit must never upload a draft.
 */
internal class ProfileSync(initial: JSONObject, local: JSONObject? = null) {
    var saved = initial
        private set
    var pending = local
        private set
    val current get() = pending ?: saved
    var revision = -1L
        private set
    val online get() = revision >= 0
    // Saving a single layout as a copy submits a different profile than the
    // local draft. Keep the original until the PC acknowledges the merged copy.
    private var submitted: JSONObject? = null
    val sending get() = submitted != null

    fun disconnect() {
        revision = -1
        submitted = null
    }

    fun receive(profile: JSONObject, value: Long, welcome: Boolean) {
        if (!welcome && (!online || value < revision)) return
        revision = value
        saved = profile
        if (sameJson(pending, saved) || sameJson(submitted, saved)) pending = null
        submitted = null
    }

    fun edit(value: JSONObject) {
        pending = if (sameJson(value, saved)) null else value
        submitted = null
    }

    fun discard() {
        pending = null
        submitted = null
    }

    fun failed() { submitted = null }

    fun request(expected: Long, copyName: String? = null): JSONObject? {
        val local = pending ?: return null
        if (expected != revision || !online || sending) return null
        val value = if (copyName == null) local else {
            if (saved.getJSONObject("layouts").length() >= 32 || copyName.isBlank() || copyName.length > 64) return null
            val merged = LayoutDraft(saved)
            merged.create(copyName, local.layout())
            if (merged.profile.toString().toByteArray().size > 512 * 1024) return null
            merged.profile
        }
        submitted = value
        return JSONObject().put("type", "save").put("profile", value).put("revision", revision)
    }
}

// JSONObject equality is identity, and Rust may reorder object keys on serialization.
private fun sameJson(a: Any?, b: Any?): Boolean = when {
    a is JSONObject && b is JSONObject -> a.length() == b.length() &&
        a.keys().asSequence().all { b.has(it) && sameJson(a.get(it), b.get(it)) }
    a is JSONArray && b is JSONArray -> a.length() == b.length() &&
        (0 until a.length()).all { sameJson(a.get(it), b.get(it)) }
    a is Number && b is Number -> a.toDouble() == b.toDouble()
    else -> a == b
}
