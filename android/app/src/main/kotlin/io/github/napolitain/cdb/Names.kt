package io.github.napolitain.cdb

/** Turns the names of the library, such as `af-s-priority`, into words for people. */
object Names {
    private val names = mapOf(
        "mode" to "Mode", "iso" to "ISO", "save-to" to "Save photos to", "exposure-compensation" to "Exposure",
        "shutter-speed" to "Shutter", "dro" to "Dynamic range", "steadyshot" to "SteadyShot", "drive" to "Drive mode",
        "high-iso-nr" to "High ISO noise reduction", "long-exposure-nr" to "Long exposure noise reduction",
        "eye" to "Which eye", "subject" to "Subject to follow", "touch" to "Touch screen", "silent" to "Silent shooting",
    )
    private val words = mapOf(
        "iso" to "ISO", "af" to "AF", "nr" to "noise reduction", "aps" to "APS", "hlg" to "HLG", "heif" to "HEIF",
        "jpeg" to "JPEG", "raw" to "RAW", "ae" to "AE", "awb" to "Auto white balance", "dmf" to "manual focus", "vh" to "V/H",
        "srgb" to "sRGB", "xavc" to "XAVC", "xs" to "XS", "xl" to "XL", "steadyshot" to "SteadyShot", "mf" to "MF", "usb" to "USB",
    )
    private val hyphenated = listOf("aps-c" to "APS-C", "af-s" to "AF-S", "af-c" to "AF-C", "af-a" to "AF-A", "slow-quick" to "Slow and quick")

    /** The groups of the settings screen. A setting belongs to the first whose start it has. */
    private val groups = listOf(
        "Exposure" to listOf("mode", "aperture", "shutter-speed", "iso", "exposure", "metering", "face-metering", "flash", "wireless-flash", "red-eye", "bulb"),
        "Movie" to listOf("movie", "slow-quick", "proxy", "time-code", "user-bit", "gamma-assist"),
        "Focus" to listOf("focus-mode", "focus-area", "af-", "full-time", "magnifier", "pre-af", "subject", "eye", "person", "animal", "bird", "insect", "vehicle", "plane", "car-", "train", "face-frame"),
        "Picture" to listOf("file-format", "heif", "hlg", "jpeg", "image", "aspect", "color", "white", "awb", "dro", "creative", "look", "high-iso", "long-exposure", "aps-c", "distortion", "chromatic", "shading", "breathing"),
        "Picture profile" to listOf("profile"),
        "Shooting" to listOf("drive", "silent", "shutter-type", "front-curtain", "anti", "bracket", "focus-bracket", "interval", "pixel-shift", "steadyshot", "zoom"),
        "Storage" to listOf("save-to", "slot", "auto-switch", "movie-slot"),
    )
    private const val OTHER = "Screen and sound"

    /** What a setting is called. */
    fun of(name: String): String = names[name] ?: sentence(name)

    /** How a value of a setting is written. */
    fun value(name: String, value: String): String = when {
        name == "aperture" -> value.toDoubleOrNull()?.let { "f/$value" } ?: value
        name == "save-to" -> mapOf("both" to "cards and phone", "computer" to "phone only", "camera" to "cards only")[value] ?: value
        value.firstOrNull()?.isLetter() == true -> sentence(value)
        else -> value
    }

    private fun sentence(name: String): String {
        val special = hyphenated.firstOrNull { name == it.first || name.startsWith(it.first + "-") }
        val rest = if (special == null) name else name.removePrefix(special.first).removePrefix("-")
        val spoken = rest.split('-').filter { it.isNotEmpty() }.map { words[it] ?: if (it.length == 1) it.uppercase() else it }
        return (listOfNotNull(special?.second) + spoken).joinToString(" ").replaceFirstChar { it.uppercase() }
    }

    /** The title of the group a setting belongs to. */
    fun group(name: String): String = groups.firstOrNull { (_, starts) -> starts.any(name::startsWith) }?.first ?: OTHER

    /** Where a setting comes in its group: in the order of [groups], the most used first. */
    fun place(name: String): Int = groups.firstOrNull { it.first == group(name) }?.second.orEmpty().indexOfFirst(name::startsWith)

    /** All groups, in the order to show them. */
    val order = groups.map { it.first } + OTHER
}
