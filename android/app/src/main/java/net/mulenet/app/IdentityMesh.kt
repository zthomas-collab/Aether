package net.mulenet.app

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Email
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Share
import androidx.compose.material3.Button
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.google.zxing.BarcodeFormat
import com.google.zxing.MultiFormatWriter
import kotlin.math.floor

@Composable
internal fun MeshScreen(modifier: Modifier) {
    Column(modifier.verticalScroll(rememberScrollState()).padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        PageHeader("CONNECTIVITY", "Mesh status", "Check which paths are available for queued messages.")
        Surface(color = Color(0xFF102929), border = BorderStroke(1.dp, Color(0xFF285052)), shape = RoundedCornerShape(24.dp)) {
            Box(Modifier.fillMaxWidth().height(184.dp)) {
                Radar(Modifier.fillMaxWidth().height(184.dp))
                Column(Modifier.align(Alignment.BottomStart).padding(17.dp)) {
                    Badge("DEMO", Amber, Color(0xFF2D241A))
                    Spacer(Modifier.height(5.dp))
                    Text("No live connections", color = Text, fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
                }
            }
        }
        StatusRow(Icons.Default.Share, "Nearby mesh", "Bluetooth discovery", "Offline")
        StatusRow(Icons.Default.Info, "Internet bridge", "Relay connection", "Offline")
        StatusRow(Icons.Default.Email, "Packet queue", "Local preview only", "Demo")
        Text("The preview shows where connection and delivery states appear in the app.", color = Muted, fontSize = 14.sp, lineHeight = 20.sp)
    }
}

@Composable
internal fun IdentityScreen(modifier: Modifier, onCopy: () -> Unit) {
    Column(modifier.verticalScroll(rememberScrollState()).padding(20.dp)) {
        PageHeader("ACCOUNT", "Your identity", "Share a public identity when adding a contact.")
        Spacer(Modifier.height(18.dp))
        Surface(color = Panel, border = BorderStroke(1.dp, Line), shape = RoundedCornerShape(24.dp)) {
            Column(Modifier.fillMaxWidth().padding(18.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Badge("DEMO IDENTITY", Amber, Color(0xFF2D241A))
                Spacer(Modifier.height(14.dp))
                DemoQr()
                Spacer(Modifier.height(14.dp))
                Text(OwnId, color = Text, fontFamily = FontFamily.Monospace, fontSize = 15.sp, textAlign = TextAlign.Center)
                Spacer(Modifier.height(12.dp))
                Button(onClick = onCopy, modifier = Modifier.fillMaxWidth().height(48.dp)) { Text("Copy demo ID") }
            }
        }
        Spacer(Modifier.height(14.dp))
        StatusRow(Icons.Default.Lock, "Public identity", "This sample QR contains a demo ID.", "Sample")
    }
}

@Composable
private fun DemoQr() {
    val matrix = remember { MultiFormatWriter().encode("mulenet-demo:$OwnId", BarcodeFormat.QR_CODE, 1, 1) }
    Canvas(
        Modifier.size(168.dp).clip(RoundedCornerShape(12.dp)).background(Text)
            .semantics { contentDescription = "Sample QR code for the MuleNet demo account ID" },
    ) {
        val pixel = floor(size.minDimension / matrix.width)
        val inset = (size.minDimension - matrix.width * pixel) / 2
        for (y in 0 until matrix.height) {
            for (x in 0 until matrix.width) {
                if (matrix[x, y]) drawRect(Ink, Offset(inset + x * pixel, inset + y * pixel), Size(pixel, pixel))
            }
        }
    }
}
