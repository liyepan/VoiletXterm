package com.linuxacme.voiletxterm.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.PlainTooltip
import androidx.compose.material3.TooltipBox
import androidx.compose.material3.TooltipDefaults
import androidx.compose.material3.rememberTooltipState
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.KeyboardArrowUp
import androidx.compose.material.icons.rounded.Menu
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.VerticalSplit
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.linuxacme.voiletxterm.model.AppConfig
import com.linuxacme.voiletxterm.model.Protocol
import com.linuxacme.voiletxterm.model.SeedPalette
import com.linuxacme.voiletxterm.model.SessionProfile
import com.linuxacme.voiletxterm.model.ThemeMode
import com.linuxacme.voiletxterm.session.SessionState
import com.linuxacme.voiletxterm.storage.ConfigStore
import com.linuxacme.voiletxterm.storage.CredentialStore
import com.linuxacme.voiletxterm.term.TerminalController
import java.util.UUID

class TerminalTabState(
    val id: String = UUID.randomUUID().toString(),
    val primary: TerminalController
) {
    var secondary by mutableStateOf<TerminalController?>(null)
    var activePaneIndex by mutableStateOf(0) // 0 = primary, 1 = secondary
    var searchVisible by mutableStateOf(false)

    val activeController: TerminalController
        get() = if (activePaneIndex == 1 && secondary != null) secondary!! else primary

    fun closeAll() {
        primary.close()
        secondary?.close()
    }
}

@Composable
fun MainWorkspace(
    configStore: ConfigStore,
    credentialStore: CredentialStore,
    themeOverride: ThemeMode?,
    initialSessions: List<SessionProfile>
) {
    var config by remember {
        mutableStateOf(
            configStore.loadConfig().let { loaded ->
                if (themeOverride != null) loaded.copy(themeMode = themeOverride) else loaded
            }
        )
    }
    val sessions = remember { mutableStateListOf<SessionProfile>().apply { addAll(configStore.loadSessions()) } }
    val tabs = remember { mutableStateListOf<TerminalTabState>() }
    var activeTabId by remember { mutableStateOf<String?>(null) }

    var editingSession by remember { mutableStateOf<SessionProfile?>(null) }
    var showSessionDialog by remember { mutableStateOf(false) }
    var dialogDefaultProtocol by remember { mutableStateOf(Protocol.SSH) }
    var showSettingsDialog by remember { mutableStateOf(false) }
    var terminalFocusToken by remember { mutableStateOf(0) }

    fun updateConfig(next: AppConfig) {
        config = next
        configStore.saveConfig(next)
    }

    fun openSessionTab(profile: SessionProfile) {
        val controller = TerminalController(
            profile = profile,
            credentialStore = credentialStore,
            scrollbackLines = config.scrollbackLines
        )
        val tab = TerminalTabState(primary = controller)
        tabs.add(tab)
        activeTabId = tab.id
        controller.connect()

        // Update lastUsedAt if saved
        val idx = sessions.indexOfFirst { it.id == profile.id }
        if (idx >= 0) {
            sessions[idx] = sessions[idx].copy(lastUsedAt = System.currentTimeMillis())
            configStore.saveSessions(sessions.toList())
        }
    }

    fun closeTab(tab: TerminalTabState) {
        val idx = tabs.indexOf(tab)
        if (idx < 0) return
        tab.closeAll()
        tabs.removeAt(idx)
        if (activeTabId == tab.id) {
            activeTabId = tabs.getOrNull((idx - 1).coerceAtLeast(0))?.id
        }
    }

    fun toggleSplit(tab: TerminalTabState) {
        val sec = tab.secondary
        if (sec != null) {
            sec.close()
            tab.secondary = null
            tab.activePaneIndex = 0
        } else {
            val clone = TerminalController(
                profile = tab.primary.profile,
                credentialStore = credentialStore,
                scrollbackLines = config.scrollbackLines
            )
            tab.secondary = clone
            tab.activePaneIndex = 1
            clone.connect()
        }
    }

    LaunchedEffect(Unit) {
        initialSessions.forEach { openSessionTab(it) }
    }

    DisposableEffect(Unit) {
        onDispose {
            tabs.forEach { it.closeAll() }
        }
    }

    val activeTab = tabs.firstOrNull { it.id == activeTabId }
    val terminalFont = remember(config.fontFamily) { VoiletFonts.resolveTerminalFont(config.fontFamily) }

    VoiletMaterialTheme(themeMode = config.themeMode, seedPalette = config.seedPalette) {
        Surface(
            color = MaterialTheme.colorScheme.background,
            modifier = Modifier.fillMaxSize()
        ) {
            Column(modifier = Modifier.fillMaxSize()) {
                // Top Bar
                Surface(
                    color = MaterialTheme.colorScheme.surfaceContainer,
                    tonalElevation = 2.dp,
                    modifier = Modifier.fillMaxWidth().height(54.dp)
                ) {
                    Row(
                        modifier = Modifier.fillMaxSize().padding(horizontal = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        IconButton(onClick = { updateConfig(config.copy(sidebarVisible = !config.sidebarVisible)) }) {
                            Icon(Icons.Rounded.Menu, contentDescription = "切换侧边栏")
                        }

                        // Scrollable Tab Strip
                        Row(
                            modifier = Modifier.weight(1f).horizontalScroll(rememberScrollState()),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            tabs.forEach { tab ->
                                TabChip(
                                    tab = tab,
                                    selected = tab.id == activeTabId,
                                    onSelect = { activeTabId = tab.id },
                                    onClose = { closeTab(tab) }
                                )
                            }

                            IconButton(
                                onClick = {
                                    editingSession = null
                                    dialogDefaultProtocol = Protocol.SSH
                                    showSessionDialog = true
                                },
                                modifier = Modifier.size(36.dp)
                            ) {
                                Icon(Icons.Rounded.Add, contentDescription = "新建会话")
                            }
                        }

                        // Active tab actions
                        if (activeTab != null) {
                            val toolbarController = activeTab.activeController
                            val toolbarSnap by toolbarController.snapshot.collectAsState()
                            val canCopy = toolbarSnap.selectionStart != null &&
                                toolbarSnap.selectionEnd != null &&
                                ClipboardActions.hasSelection(toolbarController)
                            ToolbarIconButton(
                                tooltip = "复制选中内容 (Ctrl+Shift+C)",
                                enabled = canCopy,
                                onClick = {
                                    ClipboardActions.copySelection(toolbarController)
                                    terminalFocusToken++
                                }
                            ) {
                                Icon(
                                    Icons.Rounded.ContentCopy,
                                    contentDescription = "复制 (Ctrl+Shift+C)",
                                    tint = if (canCopy) MaterialTheme.colorScheme.onSurfaceVariant else MaterialTheme.colorScheme.onSurface.copy(alpha = 0.38f)
                                )
                            }
                            ToolbarIconButton(
                                tooltip = "粘贴剪贴板内容 (Ctrl+Shift+V)",
                                onClick = {
                                    ClipboardActions.pasteClipboard(toolbarController)
                                    terminalFocusToken++
                                }
                            ) {
                                Icon(
                                    Icons.Rounded.ContentPaste,
                                    contentDescription = "粘贴 (Ctrl+Shift+V)",
                                    tint = MaterialTheme.colorScheme.onSurfaceVariant
                                )
                            }
                            IconButton(onClick = { activeTab.searchVisible = !activeTab.searchVisible }) {
                                Icon(
                                    Icons.Rounded.Search,
                                    contentDescription = "标签内搜索 (Ctrl+Shift+F)",
                                    tint = if (activeTab.searchVisible) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant
                                )
                            }
                            IconButton(onClick = { toggleSplit(activeTab) }) {
                                Icon(
                                    Icons.Rounded.VerticalSplit,
                                    contentDescription = "左右分屏 (Ctrl+Shift+D)",
                                    tint = if (activeTab.secondary != null) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant
                                )
                            }
                        }

                        // Material You Seed Color Swatches Pill
                        Surface(
                            color = MaterialTheme.colorScheme.surfaceContainerHigh,
                            shape = RoundedCornerShape(20.dp)
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 6.dp),
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                SeedPalette.entries.forEach { seed ->
                                    val selected = config.seedPalette == seed
                                    Box(
                                        modifier = Modifier
                                            .size(if (selected) 18.dp else 14.dp)
                                            .clip(CircleShape)
                                            .background(Color(seed.accentHex))
                                            .then(
                                                if (selected) Modifier.border(2.dp, MaterialTheme.colorScheme.onSurface, CircleShape)
                                                else Modifier
                                            )
                                            .clickable { updateConfig(config.copy(seedPalette = seed)) }
                                    )
                                }
                            }
                        }

                        IconButton(onClick = { showSettingsDialog = true }) {
                            Icon(Icons.Rounded.Settings, contentDescription = "外观与终端设置")
                        }
                    }
                }

                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f))

                // Main Content Area
                Row(modifier = Modifier.fillMaxSize()) {
                    if (config.sidebarVisible) {
                        SessionSidebar(
                            sessions = sessions,
                            widthDp = config.sidebarWidthDp,
                            onWidthChange = { nextW -> updateConfig(config.copy(sidebarWidthDp = nextW)) },
                            onNewSession = {
                                editingSession = null
                                dialogDefaultProtocol = Protocol.SSH
                                showSessionDialog = true
                            },
                            onConnect = { openSessionTab(it) },
                            onEdit = {
                                editingSession = it
                                dialogDefaultProtocol = it.protocol
                                showSessionDialog = true
                            },
                            onDelete = { target ->
                                sessions.removeAll { it.id == target.id }
                                credentialStore.deletePassword(target.id)
                                configStore.saveSessions(sessions.toList())
                            }
                        )
                    }

                    // Terminal Workspace or Welcome
                    Box(modifier = Modifier.weight(1f).fillMaxHeight()) {
                        if (activeTab == null) {
                            WelcomeScreen(
                                recentSessions = sessions.sortedByDescending { it.lastUsedAt },
                                onQuickNew = { proto ->
                                    editingSession = null
                                    dialogDefaultProtocol = proto
                                    showSessionDialog = true
                                },
                                onConnect = { openSessionTab(it) }
                            )
                        } else {
                            TerminalTabWorkspace(
                                tab = activeTab,
                                fontFamily = terminalFont,
                                fontSizeSp = config.fontSizeSp,
                                autoCopyOnSelect = config.autoCopyOnSelect,
                                onZoomDelta = { delta ->
                                    val next = (config.fontSizeSp + delta).coerceIn(10f, 28f)
                                    updateConfig(config.copy(fontSizeSp = next))
                                },
                                onZoomReset = { updateConfig(config.copy(fontSizeSp = 14f)) },
                                onToggleSplit = { toggleSplit(activeTab) },
                                focusRequestToken = terminalFocusToken
                            )
                        }
                    }
                }
            }

            if (showSessionDialog) {
                SessionEditorDialog(
                    initial = editingSession,
                    defaultProtocol = dialogDefaultProtocol,
                    onDismiss = { showSessionDialog = false },
                    onConfirm = { res ->
                        showSessionDialog = false
                        val saved = res.profile
                        if (res.newPassword != null) {
                            if (res.newPassword.isEmpty()) {
                                credentialStore.deletePassword(saved.id)
                            } else {
                                credentialStore.savePassword(saved.id, res.newPassword)
                            }
                        }
                        val existingIdx = sessions.indexOfFirst { it.id == saved.id }
                        if (existingIdx >= 0) {
                            sessions[existingIdx] = saved
                        } else {
                            sessions.add(0, saved)
                        }
                        configStore.saveSessions(sessions.toList())
                        if (res.connectImmediately) {
                            openSessionTab(saved)
                        }
                    }
                )
            }

            if (showSettingsDialog) {
                SettingsDialog(
                    config = config,
                    onConfigChange = { updateConfig(it) },
                    onDismiss = { showSettingsDialog = false }
                )
            }
        }
    }
}

@Composable
private fun TabChip(
    tab: TerminalTabState,
    selected: Boolean,
    onSelect: () -> Unit,
    onClose: () -> Unit
) {
    val snap by tab.primary.snapshot.collectAsState()
    val disconnected = snap.state == SessionState.DISCONNECTED
    val bg = if (selected) MaterialTheme.colorScheme.secondaryContainer else MaterialTheme.colorScheme.surfaceContainerHigh
    val fg = if (selected) MaterialTheme.colorScheme.onSecondaryContainer else MaterialTheme.colorScheme.onSurfaceVariant
    val dotColor = when (snap.state) {
        SessionState.CONNECTED -> Color(0xFF4CAF50)
        SessionState.CONNECTING -> Color(0xFFFFB300)
        SessionState.DISCONNECTED -> MaterialTheme.colorScheme.error
    }

    Surface(
        onClick = onSelect,
        color = bg,
        shape = RoundedCornerShape(14.dp),
        modifier = Modifier.height(38.dp)
    ) {
        Row(
            modifier = Modifier.padding(start = 12.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Box(modifier = Modifier.size(8.dp).clip(CircleShape).background(dotColor))
            Text(
                text = if (disconnected) "${snap.title} (已断开)" else snap.title,
                style = MaterialTheme.typography.labelLarge,
                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                color = fg,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.width(150.dp)
            )
            IconButton(onClick = onClose, modifier = Modifier.size(28.dp)) {
                Icon(Icons.Rounded.Close, contentDescription = "关闭标签", tint = fg, modifier = Modifier.size(16.dp))
            }
        }
    }
}

@Composable
private fun TerminalTabWorkspace(
    tab: TerminalTabState,
    fontFamily: androidx.compose.ui.text.font.FontFamily,
    fontSizeSp: Float,
    autoCopyOnSelect: Boolean,
    onZoomDelta: (Float) -> Unit,
    onZoomReset: () -> Unit,
    onToggleSplit: () -> Unit,
    focusRequestToken: Int = 0
) {
    val activeController = tab.activeController
    val activeSnap by activeController.snapshot.collectAsState()

    Column(modifier = Modifier.fillMaxSize()) {
        // Disconnect / Reconnect Banner
        if (activeSnap.state == SessionState.DISCONNECTED) {
            Surface(
                color = MaterialTheme.colorScheme.errorContainer,
                modifier = Modifier.fillMaxWidth()
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Text(
                        text = "${activeSnap.statusMessage}（在终端中按 R 或点击右侧按钮重连）",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onErrorContainer
                    )
                    FilledTonalButton(onClick = { activeController.reconnect() }) {
                        Icon(Icons.Rounded.Refresh, contentDescription = null, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("立即重连")
                    }
                }
            }
        }

        Box(modifier = Modifier.fillMaxSize()) {
            val sec = tab.secondary
            if (sec == null) {
                TerminalCanvas(
                    controller = tab.primary,
                    fontFamily = fontFamily,
                    fontSizeSp = fontSizeSp,
                    autoCopyOnSelect = autoCopyOnSelect,
                    isActivePane = true,
                    onRequestFocusPane = { tab.activePaneIndex = 0 },
                    onZoomDelta = onZoomDelta,
                    onZoomReset = onZoomReset,
                    onToggleSearch = { tab.searchVisible = !tab.searchVisible },
                    onToggleSplit = onToggleSplit,
                        focusRequestToken = focusRequestToken,
                    modifier = Modifier.fillMaxSize()
                )
            } else {
                Row(modifier = Modifier.fillMaxSize(), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                    TerminalCanvas(
                        controller = tab.primary,
                        fontFamily = fontFamily,
                        fontSizeSp = fontSizeSp,
                        autoCopyOnSelect = autoCopyOnSelect,
                        isActivePane = tab.activePaneIndex == 0,
                        onRequestFocusPane = { tab.activePaneIndex = 0 },
                        onZoomDelta = onZoomDelta,
                        onZoomReset = onZoomReset,
                        onToggleSearch = { tab.searchVisible = !tab.searchVisible },
                        onToggleSplit = onToggleSplit,
                        focusRequestToken = focusRequestToken,
                        modifier = Modifier.weight(1f).fillMaxHeight()
                    )
                    TerminalCanvas(
                        controller = sec,
                        fontFamily = fontFamily,
                        fontSizeSp = fontSizeSp,
                        autoCopyOnSelect = autoCopyOnSelect,
                        isActivePane = tab.activePaneIndex == 1,
                        onRequestFocusPane = { tab.activePaneIndex = 1 },
                        onZoomDelta = onZoomDelta,
                        onZoomReset = onZoomReset,
                        onToggleSearch = { tab.searchVisible = !tab.searchVisible },
                        onToggleSplit = onToggleSplit,
                        focusRequestToken = focusRequestToken,
                        modifier = Modifier.weight(1f).fillMaxHeight()
                    )
                }
            }

            // Floating Material3 Search Bar (renders seamlessly over pure Compose Canvas!)
            if (tab.searchVisible) {
                Surface(
                    color = MaterialTheme.colorScheme.surfaceContainerHigh,
                    tonalElevation = 6.dp,
                    shadowElevation = 8.dp,
                    shape = RoundedCornerShape(16.dp),
                    modifier = Modifier
                        .align(Alignment.TopEnd)
                        .padding(14.dp)
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        OutlinedTextField(
                            value = activeSnap.searchQuery,
                            onValueChange = { activeController.updateSearch(it) },
                            placeholder = { Text("搜索终端内容...", style = MaterialTheme.typography.bodySmall) },
                            singleLine = true,
                            textStyle = MaterialTheme.typography.bodySmall,
                            modifier = Modifier.width(210.dp)
                        )
                        val matchCountText = if (activeSnap.searchMatches.isEmpty()) {
                            "0/0"
                        } else {
                            "${activeSnap.activeSearchIndex + 1}/${activeSnap.searchMatches.size}"
                        }
                        Text(
                            text = matchCountText,
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                        IconButton(onClick = { activeController.prevSearchMatch() }, modifier = Modifier.size(32.dp)) {
                            Icon(Icons.Rounded.KeyboardArrowUp, contentDescription = "上一个")
                        }
                        IconButton(onClick = { activeController.nextSearchMatch() }, modifier = Modifier.size(32.dp)) {
                            Icon(Icons.Rounded.KeyboardArrowDown, contentDescription = "下一个")
                        }
                        IconButton(
                            onClick = {
                                activeController.updateSearch("")
                                tab.searchVisible = false
                            },
                            modifier = Modifier.size(32.dp)
                        ) {
                            Icon(Icons.Rounded.Close, contentDescription = "关闭搜索")
                        }
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ToolbarIconButton(
    tooltip: String,
    onClick: () -> Unit,
    enabled: Boolean = true,
    content: @Composable () -> Unit
) {
    TooltipBox(
        positionProvider = TooltipDefaults.rememberPlainTooltipPositionProvider(),
        tooltip = { PlainTooltip { Text(tooltip) } },
        state = rememberTooltipState()
    ) {
        IconButton(onClick = onClick, enabled = enabled) {
            content()
        }
    }
}
