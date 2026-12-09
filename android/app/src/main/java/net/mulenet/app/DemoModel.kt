package net.mulenet.app

internal const val OwnId = "31WQ-J8Z2-6MCP-H9NT-R247-AK5X-8D"
private val accountId = Regex("^[0-7][0-9A-HJKMNP-TV-Z]{25}$")

internal enum class Destination(val label: String) {
    Messages("Messages"),
    Mesh("Mesh"),
    Identity("Identity"),
}

internal enum class Delivery(val label: String) {
    Received("Received"), Delivered("Delivered"), Queued("Demo queue")
}

internal data class Message(
    val text: String,
    val time: String,
    val delivery: Delivery,
    val burnSeconds: Int = 0,
    val attachment: String? = null,
)

internal data class Conversation(
    val id: String,
    val label: String,
    val tone: Int,
    val messages: List<Message> = emptyList(),
    val unread: Int = 0,
)

internal fun normalizeId(entered: String): String? =
    entered.uppercase().replace("-", "").trim().takeIf(accountId::matches)
        ?.chunked(4)?.joinToString("-")

internal fun demoConversations() = listOf(
    Conversation(
        id = "42K8-M0DQ-R61X-9NAH-3BF7-TC2V-5P",
        label = "North checkpoint",
        tone = 0,
        unread = 2,
        messages = listOf(
            Message("I’m at the gate. Can you confirm the route?", "14:18", Delivery.Delivered),
            Message("Route is clear. Stay on the north trail.", "14:22", Delivery.Received),
        ),
    ),
    Conversation(
        id = "6AH1-YD75-XVTP-J20B-3ZW9-NQ8G-4F",
        label = "Base camp",
        tone = 1,
        messages = listOf(Message("I’ll hold here until you’re back in range.", "13:48", Delivery.Delivered)),
    ),
    Conversation(
        id = "1TW9-G8PZ-V0CF-A4DY-H2Q6-MB5S-7N",
        label = "Trail partner",
        tone = 2,
        messages = listOf(Message("I have the offline map. See you at the fork.", "12:06", Delivery.Received)),
    ),
)
