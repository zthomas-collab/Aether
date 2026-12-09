package net.mulenet.app

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AccountCircle
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Email
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Share
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalInspectionMode
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch

@Composable
internal fun MuleNetApp() {
    val context = LocalContext.current
    var destination by rememberSaveable { mutableStateOf(Destination.Messages) }
    var currentId by rememberSaveable { mutableStateOf<String?>(null) }
    var showContact by rememberSaveable { mutableStateOf(false) }
    var chats by remember { mutableStateOf(demoConversations()) }
    val screenState = rememberSaveableStateHolder()
    val snackbar = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    val selected = chats.firstOrNull { it.id == currentId }

    if (!LocalInspectionMode.current) BackHandler(selected != null) { currentId = null }
    Scaffold(
        containerColor = Ink,
        contentWindowInsets = WindowInsets.safeDrawing,
        snackbarHost = { SnackbarHost(snackbar) },
        bottomBar = { if (selected == null) MuleNav(destination) { destination = it } },
    ) { padding ->
        Box(Modifier.fillMaxSize().padding(padding).consumeWindowInsets(padding), contentAlignment = Alignment.TopCenter) {
            val page = Modifier.widthIn(max = 600.dp).fillMaxSize()
            if (selected != null) {
                ConversationScreen(selected, page, onBack = { currentId = null }) { message ->
                    chats = chats.map {
                        if (it.id == selected.id) it.copy(messages = it.messages + message) else it
                    }
                }
            } else {
                screenState.SaveableStateProvider(destination.name) {
                    when (destination) {
                        Destination.Messages -> MessagesScreen(
                            chats, page, onAdd = { showContact = true },
                            onMesh = { destination = Destination.Mesh },
                            onOpen = { chat ->
                                currentId = chat.id
                                chats = chats.map { if (it.id == chat.id) it.copy(unread = 0) else it }
                            },
                        )
                        Destination.Mesh -> MeshScreen(page)
                        Destination.Identity -> IdentityScreen(page) {
                            val clipboard = context.getSystemService(android.content.ClipboardManager::class.java)
                            clipboard?.setPrimaryClip(android.content.ClipData.newPlainText("MuleNet demo ID", OwnId))
                            if (clipboard != null && android.os.Build.VERSION.SDK_INT < 33) {
                                scope.launch { snackbar.showSnackbar("Demo ID copied") }
                            }
                        }
                    }
                }
            }
        }
    }
    if (showContact) {
        AddContactDialog(chats, onDismiss = { showContact = false }) { id ->
            val existing = chats.firstOrNull { it.id == id }
            if (existing == null) chats = listOf(Conversation(id, id, chats.size % 3)) + chats
            else chats = chats.map { if (it.id == id) it.copy(unread = 0) else it }
            showContact = false
            currentId = id
        }
    }
}

@Composable
private fun MuleNav(selected: Destination, onSelect: (Destination) -> Unit) {
    Column {
        HorizontalDivider(color = Line)
        NavigationBar(containerColor = Ink) {
            Destination.entries.forEach { destination ->
                val icon = when (destination) {
                    Destination.Messages -> Icons.Default.Email
                    Destination.Mesh -> Icons.Default.Share
                    Destination.Identity -> Icons.Default.AccountCircle
                }
                NavigationBarItem(
                    selected = destination == selected,
                    onClick = { onSelect(destination) },
                    icon = { Icon(icon, contentDescription = null) },
                    label = { Text(destination.label, maxLines = 1) },
                    colors = NavigationBarItemDefaults.colors(
                        indicatorColor = MintShade, selectedIconColor = Mint, selectedTextColor = Mint,
                        unselectedIconColor = Muted, unselectedTextColor = Muted,
                    ),
                )
            }
        }
    }
}

@Composable
private fun MessagesScreen(
    chats: List<Conversation>,
    modifier: Modifier,
    onAdd: () -> Unit,
    onMesh: () -> Unit,
    onOpen: (Conversation) -> Unit,
) {
    var searchVisible by rememberSaveable { mutableStateOf(false) }
    var query by rememberSaveable { mutableStateOf("") }
    var unreadOnly by rememberSaveable { mutableStateOf(false) }
    val filtered = chats.filter { chat ->
        (!unreadOnly || chat.unread > 0) &&
            (chat.label.contains(query.trim(), ignoreCase = true) || chat.id.contains(query.trim(), ignoreCase = true))
    }

    LazyColumn(
        modifier = modifier,
        contentPadding = PaddingValues(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 20.dp),
    ) {
        item {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Icon(painterResource(R.drawable.ic_mulenet), contentDescription = null, Modifier.size(43.dp), tint = Color.Unspecified)
                Spacer(Modifier.width(11.dp))
                Text("MuleNet", color = Text, fontWeight = FontWeight.Bold, fontSize = 23.sp, letterSpacing = (-0.8).sp)
                Spacer(Modifier.weight(1f))
                Badge("Demo", Amber, Color(0xFF2D241A))
            }
            Spacer(Modifier.height(24.dp))
            Text("MESSAGES", color = Mint, fontFamily = FontFamily.Monospace, fontSize = 11.sp, letterSpacing = 2.3.sp)
            Spacer(Modifier.height(4.dp))
            Text("Inbox", color = Text, fontWeight = FontWeight.Bold, fontSize = 42.sp, lineHeight = 48.sp, letterSpacing = (-2).sp)
            Text("Private conversations, even offline.", color = Muted, fontSize = 15.sp)
            Spacer(Modifier.height(18.dp))
            NetworkCard(onMesh)
            Spacer(Modifier.height(24.dp))
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text("Conversations", color = Text, fontSize = 21.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                IconButton(onClick = { searchVisible = !searchVisible; if (!searchVisible) query = "" }) {
                    Icon(if (searchVisible) Icons.Default.Close else Icons.Default.Search, "Toggle conversation search", tint = Muted)
                }
                Button(onClick = onAdd, contentPadding = PaddingValues(horizontal = 13.dp), modifier = Modifier.height(48.dp)) {
                    Icon(Icons.Default.Add, null, Modifier.size(18.dp))
                    Spacer(Modifier.width(4.dp))
                    Text("New chat")
                }
            }
            if (searchVisible) {
                OutlinedTextField(
                    value = query, onValueChange = { query = it }, label = { Text("Search conversations") },
                    singleLine = true, modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
                )
            }
            Row(horizontalArrangement = Arrangement.spacedBy(9.dp), modifier = Modifier.padding(top = 2.dp, bottom = 8.dp)) {
                FilterChip(selected = !unreadOnly, onClick = { unreadOnly = false }, label = { Text("All chats") })
                FilterChip(selected = unreadOnly, onClick = { unreadOnly = true }, label = { Text("Unread") })
            }
        }
        if (filtered.isEmpty()) {
            item { Text(if (unreadOnly && query.isBlank()) "You’re caught up." else "No matching conversations.", color = Muted, modifier = Modifier.padding(vertical = 24.dp)) }
        }
        items(filtered, key = { it.id }) { chat ->
            ConversationRow(chat) { onOpen(chat) }
            Spacer(Modifier.height(9.dp))
        }
    }
}

@Composable
private fun NetworkCard(onClick: () -> Unit) {
    val shape = RoundedCornerShape(22.dp)
    Box(
        Modifier.fillMaxWidth()
            .clip(shape)
            .background(Brush.horizontalGradient(listOf(Color(0xFF112A2B), Color(0xFF0D232A))))
            .border(1.dp, Color(0xFF285052), shape)
            .clickable(onClickLabel = "View mesh status", onClick = onClick),
    ) {
        Radar(Modifier.align(Alignment.CenterEnd).width(162.dp).height(130.dp))
        Column(Modifier.padding(start = 17.dp, end = 112.dp, top = 15.dp, bottom = 15.dp)) {
            Badge("PREVIEW MODE", Mint, MintShade)
            Spacer(Modifier.height(8.dp))
            Text("Mesh offline", color = Text, fontWeight = FontWeight.SemiBold, fontSize = 20.sp)
            Spacer(Modifier.height(4.dp))
            Text("Transport is disconnected.", color = Muted, fontSize = 13.sp, lineHeight = 18.sp)
        }
    }
}

@Composable
internal fun Badge(label: String, accent: Color = Mint, fill: Color = MintShade) {
    Surface(color = fill, shape = RoundedCornerShape(50)) {
        Text(label, color = accent, fontSize = 10.sp, lineHeight = 15.sp, fontWeight = FontWeight.SemiBold,
            letterSpacing = 0.55.sp, modifier = Modifier.padding(horizontal = 9.dp, vertical = 4.dp))
    }
}

@Composable
private fun ConversationRow(chat: Conversation, onOpen: () -> Unit) {
    val recent = chat.messages.lastOrNull()
    val shape = RoundedCornerShape(16.dp)
    Surface(
        onClick = onOpen, color = Panel, shape = shape,
        border = BorderStroke(1.dp, if (chat.unread > 0) Color(0xFF294C50) else Line),
    ) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 13.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            ContactMark(chat.tone)
            Spacer(Modifier.width(11.dp))
            Column(Modifier.weight(1f)) {
                Text(chat.label, color = Text, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Spacer(Modifier.height(2.dp))
                Text(recent?.text?.takeIf { it.isNotBlank() } ?: recent?.attachment ?: "No messages yet",
                    color = Muted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            if (recent != null) {
                Spacer(Modifier.width(6.dp))
                Column(horizontalAlignment = Alignment.End) {
                    Text(recent.time, color = Muted, fontSize = 11.sp)
                    Spacer(Modifier.height(4.dp))
                    if (chat.unread > 0) {
                        Box(Modifier.size(20.dp).background(Mint, CircleShape), contentAlignment = Alignment.Center) {
                            Text(chat.unread.toString(), color = Ink, fontSize = 11.sp, fontWeight = FontWeight.Bold)
                        }
                    } else if (recent.delivery == Delivery.Delivered) {
                        Icon(Icons.Default.Check, "Sample delivered state", tint = Mint, modifier = Modifier.size(15.dp))
                    } else if (recent.delivery == Delivery.Queued) {
                        Text("Demo", color = Amber, fontSize = 10.sp)
                    }
                }
            }
        }
    }
}

@Composable
internal fun ContactMark(tone: Int, size: Int = 43) {
    val color = listOf(Mint, Violet, Amber)[tone % 3]
    val icon = listOf(Icons.Default.Share, Icons.Default.AccountCircle, Icons.Default.Lock)[tone % 3]
    Box(
        Modifier.size(size.dp).background(color.copy(alpha = 0.11f), RoundedCornerShape(13.dp))
            .border(1.dp, color.copy(alpha = 0.22f), RoundedCornerShape(13.dp)),
        contentAlignment = Alignment.Center,
    ) { Icon(icon, null, tint = color, modifier = Modifier.size((size / 2).dp)) }
}

@Composable
private fun AddContactDialog(chats: List<Conversation>, onDismiss: () -> Unit, onAdd: (String) -> Unit) {
    var input by rememberSaveable { mutableStateOf("") }
    val normalized = normalizeId(input)
    val ownAccount = normalized == OwnId
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("New conversation") },
        text = {
            Column {
                Text("Enter a 26-character MuleNet account ID to try this flow. The preview checks format only.")
                Spacer(Modifier.height(12.dp))
                OutlinedTextField(
                    value = input, onValueChange = { input = it.take(48) }, singleLine = true,
                    label = { Text("Account ID") }, isError = ownAccount || (input.length >= 26 && normalized == null),
                    supportingText = { when {
                        ownAccount -> Text("Enter a different account ID.")
                        normalized != null && chats.any { it.id == normalized } -> Text("This demo conversation already exists.")
                        else -> Text("Use Crockford Base32 digits.")
                    } },
                )
            }
        },
        confirmButton = { TextButton(onClick = { normalized?.let(onAdd) }, enabled = normalized != null && !ownAccount) { Text("Open chat") } },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel") } },
    )
}

@Composable
internal fun PageHeader(label: String, title: String, description: String) {
    Text(label, color = Mint, fontFamily = FontFamily.Monospace, fontSize = 11.sp, letterSpacing = 2.2.sp)
    Spacer(Modifier.height(6.dp))
    Text(title, color = Text, fontSize = 38.sp, lineHeight = 43.sp, letterSpacing = (-1.7).sp, fontWeight = FontWeight.Bold)
    Spacer(Modifier.height(6.dp))
    Text(description, color = Muted, fontSize = 15.sp, lineHeight = 22.sp)
}

@Composable
internal fun StatusRow(icon: ImageVector, heading: String, detail: String, state: String) {
    Surface(color = Panel, border = BorderStroke(1.dp, Line), shape = RoundedCornerShape(15.dp)) {
        Row(Modifier.fillMaxWidth().padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, null, tint = Mint, modifier = Modifier.size(21.dp))
            Spacer(Modifier.width(11.dp))
            Column(Modifier.weight(1f)) {
                Text(heading, color = Text, fontWeight = FontWeight.SemiBold, fontSize = 15.sp)
                Text(detail, color = Muted, fontSize = 13.sp, lineHeight = 18.sp)
            }
            Spacer(Modifier.width(7.dp))
            Badge(state, Amber, Color(0xFF2D241A))
        }
    }
}
