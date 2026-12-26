package com.linuxacme.voiletxterm.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import com.linuxacme.voiletxterm.model.AppConfig
import com.linuxacme.voiletxterm.model.SeedPalette
import com.linuxacme.voiletxterm.model.ThemeMode
import kotlin.math.roundToInt

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SettingsDialog(
    config: AppConfig,
    onConfigChange: (AppConfig) -> Unit,
    onDismiss: () -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("外观与终端设置", style = MaterialTheme.typography.headlineSmall) },
        text = {
            Column(
                modifier = Modifier.width(480.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp)
            ) {
                Text("主题模式", style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    ThemeMode.entries.forEach { mode ->
                        FilterChip(
                            selected = config.themeMode == mode,
                            onClick = { onConfigChange(config.copy(themeMode = mode)) },
                            label = { Text(mode.label) }
                        )
                    }
                }

                Text("Material You 种子色", style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    SeedPalette.entries.forEach { seed ->
                        FilterChip(
                            selected = config.seedPalette == seed,
                            onClick = { onConfigChange(config.copy(seedPalette = seed)) },
                            leadingIcon = {
                                Box(
                                    modifier = Modifier
                                        .size(14.dp)
                                        .clip(CircleShape)
                                        .background(Color(seed.accentHex))
                                )
                            },
                            label = { Text(seed.label) }
                        )
                    }
                }

                HorizontalDivider()

                Text("终端字体", style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    listOf("JetBrains Mono NL", "System Monospace").forEach { fam ->
                        FilterChip(
                            selected = config.fontFamily == fam,
                            onClick = { onConfigChange(config.copy(fontFamily = fam)) },
                            label = { Text(fam) }
                        )
                    }
                }

                Column {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text("字号", style = MaterialTheme.typography.bodyMedium)
                        Text("${config.fontSizeSp.roundToInt()} sp", style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
                    }
                    Slider(
                        value = config.fontSizeSp,
                        onValueChange = { onConfigChange(config.copy(fontSizeSp = it.roundToInt().toFloat())) },
                        valueRange = 10f..28f,
                        steps = 17
                    )
                }

                Text("回滚缓冲行数", style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    listOf(2000, 5000, 10000, 20000).forEach { lines ->
                        FilterChip(
                            selected = config.scrollbackLines == lines,
                            onClick = { onConfigChange(config.copy(scrollbackLines = lines)) },
                            label = { Text("$lines 行") }
                        )
                    }
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("划词自动复制", style = MaterialTheme.typography.bodyMedium)
                        Text(
                            "鼠标拖动/双击/三击选中终端文本时自动写入剪贴板",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                    Switch(
                        checked = config.autoCopyOnSelect,
                        onCheckedChange = { onConfigChange(config.copy(autoCopyOnSelect = it)) }
                    )
                }
            }
        },
        confirmButton = {
            Button(onClick = onDismiss) {
                Text("完成")
            }
        }
    )
}
