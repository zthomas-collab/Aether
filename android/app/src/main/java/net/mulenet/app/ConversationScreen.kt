package net.mulenet.app

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalInspectionMode
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.time.LocalTime
import java.time.format.DateTimeFormatter

private val burnChoices = listOf(0 to "Off", 30 to "30 seconds", 300 to "5 minutes", 3600 to "1 hour")

@Composable
internal fun ConversationScreen(
    chat: Conversation,
    modifier: Modifier,
    onBack: () -> Unit,
    onSend: (Message) -> Unit,
) {
    var message by remember(chat.id) { mutableStateOf("") }
    var hasPhoto by remember(chat.id) { mutableStateOf(false) }
    var burn by remember(chat.id) { mutableIntStateOf(0) }
    var menuOpen by remember { mutableStateOf(false) }
    val listState = rememberLazyListState()
    val photoPicker = if (LocalInspectionMode.current) {
        null
    } else {
        rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
            if (uri != null) hasPhoto = true
        }
    }

    LaunchedEffect(chat.messages.size) {
        if (chat.messages.isNotEmpty()) listState.scrollToItem(chat.messages.lastIndex)
    }

    Column(modifier.imePadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back to conversations") }
            ContactMark(chat.tone, 36)
            Spacer(Modifier.width(9.dp))
            Column(Modifier.weight(1f)) {
                Text(chat.label, color = Text, fontWeight = FontWeight.SemiBold, fontSize = 17.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(chat.id, color = Muted, fontFamily = FontFamily.Monospace, fontSize = 10.sp, lineHeight = 14.sp)
            }
        }
        HorizontalDivider(color = Line, modifier = Modifier.padding(top = 8.dp))
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Default.Lock, null, tint = Mint, modifier = Modifier.size(16.dp))
            Spacer(Modifier.width(7.dp))
            Text("Demo · no live transport", color = Muted, fontSize = 13.sp)
        }
        LazyColumn(
            state = listState,
            modifier = Modifier.weight(1f).fillMaxWidth(),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp),
            verticalArrangement = Arrangement.spacedBy(13.dp),
        ) {
            items(chat.messages) { entry -> MessageBubble(entry) }
            if (chat.messages.isEmpty()) {
                item { Text("No messages yet. Try the demo composer below.", color = Muted, fontSize = 15.sp) }
            }
        }
        HorizontalDivider(color = Line)
        Column(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                androidx.compose.foundation.layout.Box {
                    FilterChip(
                        selected = burn != 0,
                        onClick = { menuOpen = true },
                        label = { Text(if (burn == 0) "Timer off" else "Timer · ${burnLabel(burn)}") },
                    )
                    DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                        burnChoices.forEach { (seconds, label) ->
                            DropdownMenuItem(
                                text = { Text(if (seconds == 0) label else "$label after read") },
                                onClick = { burn = seconds; menuOpen = false },
                            )
                        }
                    }
                }
                if (hasPhoto) {
                    Spacer(Modifier.width(8.dp))
                    Text("Photo selected", color = Mint, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    IconButton(onClick = { hasPhoto = false }) { Icon(Icons.Default.Close, "Remove selected photo") }
                }
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                IconButton(onClick = { photoPicker?.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }) {
                    Icon(Icons.Default.Add, "Select a photo", tint = Mint)
                }
                OutlinedTextField(
                    value = message, onValueChange = { message = it.take(4000) }, modifier = Modifier.weight(1f),
                    placeholder = { Text("Write a demo message") }, shape = RoundedCornerShape(18.dp), maxLines = 4,
                )
                FilledIconButton(
                    onClick = {
                        onSend(Message(
                            text = message.trim(), time = LocalTime.now().format(DateTimeFormatter.ofPattern("HH:mm")),
                            delivery = Delivery.Queued, burnSeconds = burn,
                            attachment = if (hasPhoto) "Photo attachment" else null,
                        ))
                        message = ""
                        hasPhoto = false
                    },
                    enabled = message.isNotBlank() || hasPhoto,
                    modifier = Modifier.size(48.dp),
                ) { Icon(Icons.AutoMirrored.Filled.Send, "Add message to demo queue") }
            }
        }
    }
}

@Composable
private fun MessageBubble(message: Message) {
    val outgoing = message.delivery != Delivery.Received
    Column(
        Modifier.fillMaxWidth(), horizontalAlignment = if (outgoing) Alignment.End else Alignment.Start,
    ) {
        Surface(
            color = if (outgoing) MintShade else Panel,
            border = BorderStroke(1.dp, if (outgoing) ColorForSent else Line),
            shape = RoundedCornerShape(17.dp), modifier = Modifier.widthIn(max = 316.dp),
        ) {
            Column(Modifier.padding(horizontal = 13.dp, vertical = 10.dp)) {
                message.attachment?.let { Text(it, color = Mint, fontWeight = FontWeight.SemiBold, fontSize = 13.sp) }
                if (message.text.isNotEmpty()) Text(message.text, color = Text, fontSize = 15.sp, lineHeight = 22.sp)
                if (message.burnSeconds > 0) Text(
                    "Demo timer · ${burnLabel(message.burnSeconds)} after read",
                    color = Mint, fontSize = 12.sp, modifier = Modifier.padding(top = 6.dp),
                )
            }
        }
        Spacer(Modifier.height(3.dp))
        Text(
            "${message.time}  ·  ${message.delivery.label}",
            color = if (message.delivery == Delivery.Queued) Amber else Muted, fontSize = 11.sp,
        )
    }
}

private val ColorForSent = androidx.compose.ui.graphics.Color(0xFF2A5A53)
private fun burnLabel(burn: Int) = burnChoices.first { it.first == burn }.second
