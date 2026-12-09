package net.mulenet.app

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.tooling.preview.Preview

internal val Ink = Color(0xFF091119)
internal val Panel = Color(0xFF101D28)
internal val Raised = Color(0xFF142432)
internal val Line = Color(0xFF253744)
internal val Text = Color(0xFFF0F6F7)
internal val Muted = Color(0xFFA4B6C2)
internal val Mint = Color(0xFF64F4D4)
internal val MintShade = Color(0xFF10312E)
internal val Amber = Color(0xFFFFC985)
internal val Violet = Color(0xFFD0B9FF)

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(
            statusBarStyle = androidx.activity.SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = androidx.activity.SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
        )
        setContent { MuleNetTheme { MuleNetApp() } }
    }
}

@Composable
internal fun MuleNetTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = darkColorScheme(
            primary = Mint,
            onPrimary = Ink,
            secondary = Violet,
            background = Ink,
            surface = Panel,
            surfaceVariant = Raised,
            onBackground = Text,
            onSurface = Text,
            onSurfaceVariant = Muted,
            outline = Line,
            error = Color(0xFFFFA9A9),
        ),
        content = content,
    )
}

@Preview(name = "MuleNet · Messages", widthDp = 390, heightDp = 844, showBackground = true)
@Composable
private fun PreviewMuleNet() {
    MuleNetTheme { MuleNetApp() }
}

@Preview(name = "MuleNet · Conversation", widthDp = 390, heightDp = 844)
@Composable
private fun PreviewConversation() {
    MuleNetTheme {
        Surface(color = Ink) {
            ConversationScreen(demoConversations().first(), Modifier.fillMaxSize(), onBack = {}, onSend = {})
        }
    }
}

@Preview(name = "MuleNet · Mesh", widthDp = 390, heightDp = 844)
@Composable
private fun PreviewMesh() {
    MuleNetTheme { Surface(color = Ink) { MeshScreen(Modifier.fillMaxSize()) } }
}

@Preview(name = "MuleNet · Identity", widthDp = 390, heightDp = 844)
@Composable
private fun PreviewIdentity() {
    MuleNetTheme { Surface(color = Ink) { IdentityScreen(Modifier.fillMaxSize(), onCopy = {}) } }
}
