package com.linuxacme.voiletxterm.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import com.linuxacme.voiletxterm.model.Protocol
import com.linuxacme.voiletxterm.model.SerialFlowControl
import com.linuxacme.voiletxterm.model.SerialParity
import com.linuxacme.voiletxterm.model.SessionProfile
import com.linuxacme.voiletxterm.session.SerialTransport

data class SessionDialogResult(
    val profile: SessionProfile,
    val newPassword: String?,       // null = keep existing, "" = clear, non-empty = save
    val connectImmediately: Boolean
)

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun SessionEditorDialog(
    initial: SessionProfile?,
    defaultProtocol: Protocol = Protocol.SSH,
    onDismiss: () -> Unit,
    onConfirm: (SessionDialogResult) -> Unit
) {
    val isEdit = initial != null
    var protocol by remember { mutableStateOf(initial?.protocol ?: defaultProtocol) }
    var name by remember { mutableStateOf(initial?.name ?: "") }
    var host by remember { mutableStateOf(initial?.host ?: "") }
    var portText by remember {
        mutableStateOf(
            (initial?.port ?: if (defaultProtocol == Protocol.TELNET) 23 else 22).toString()
        )
    }
    var username by remember { mutableStateOf(initial?.username ?: System.getProperty("user.name").orEmpty()) }
    var password by remember { mutableStateOf("") }
    var showPassword by remember { mutableStateOf(false) }
    var clearSavedPassword by remember { mutableStateOf(false) }
    var identityFile by remember { mutableStateOf(initial?.identityFile ?: "") }
    var extraSshArgs by remember { mutableStateOf(initial?.extraSshArgs ?: "") }

    // Serial fields
    var detectedPorts by remember { mutableStateOf(SerialTransport.listAvailablePorts()) }
    var serialPort by remember { mutableStateOf(initial?.serialPort ?: detectedPorts.firstOrNull()?.systemPortPath ?: "") }
    var baudRate by remember { mutableStateOf(initial?.baudRate ?: 115200) }
    var dataBits by remember { mutableStateOf(initial?.dataBits ?: 8) }
    var parity by remember { mutableStateOf(initial?.parity ?: SerialParity.NONE) }
    var stopBits by remember { mutableStateOf(initial?.stopBits ?: 1) }
    var flowControl by remember { mutableStateOf(initial?.flowControl ?: SerialFlowControl.NONE) }
    var localEcho by remember { mutableStateOf(initial?.localEcho ?: false) }

    var validationError by remember { mutableStateOf<String?>(null) }

    fun submit(connectNow: Boolean) {
        when (protocol) {
            Protocol.SSH, Protocol.TELNET -> {
                if (host.trim().isEmpty()) {
                    validationError = "请输入主机地址或 IP"
                    return
                }
                val parsedPort = portText.trim().toIntOrNull()
                if (parsedPort == null || parsedPort !in 1..65535) {
                    validationError = "端口必须在 1–65535 之间"
                    return
                }
                val hadPwd = initial?.hasSavedPassword == true
                val hasPwdNow = when {
                    password.isNotEmpty() -> true
                    clearSavedPassword -> false
                    else -> hadPwd
                }
                val pwdChange: String? = when {
                    password.isNotEmpty() -> password
                    clearSavedPassword -> ""
                    else -> null
                }
                val profile = (initial ?: SessionProfile()).copy(
                    name = name.trim(),
                    protocol = protocol,
                    host = host.trim(),
                    port = parsedPort,
                    username = if (protocol == Protocol.SSH) username.trim() else "",
                    identityFile = if (protocol == Protocol.SSH) identityFile.trim() else "",
                    extraSshArgs = if (protocol == Protocol.SSH) extraSshArgs.trim() else "",
                    hasSavedPassword = if (protocol == Protocol.SSH) hasPwdNow else false
                )
                onConfirm(SessionDialogResult(profile, if (protocol == Protocol.SSH) pwdChange else null, connectNow))
            }
            Protocol.SERIAL -> {
                if (serialPort.trim().isEmpty()) {
                    validationError = "请选择或输入串口设备路径（如 /dev/ttyUSB0 或 COM3）"
                    return
                }
                val profile = (initial ?: SessionProfile()).copy(
                    name = name.trim(),
                    protocol = Protocol.SERIAL,
                    serialPort = serialPort.trim(),
                    baudRate = baudRate,
                    dataBits = dataBits,
                    parity = parity,
                    stopBits = stopBits,
                    flowControl = flowControl,
                    localEcho = localEcho
                )
                onConfirm(SessionDialogResult(profile, null, connectNow))
            }
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = {
            Text(
                text = if (isEdit) "编辑会话" else "新建会话",
                style = MaterialTheme.typography.headlineSmall
            )
        },
        text = {
            Column(
                modifier = Modifier
                    .width(500.dp)
                    .heightIn(max = 520.dp)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                    Protocol.entries.forEachIndexed { idx, p ->
                        SegmentedButton(
                            selected = protocol == p,
                            onClick = {
                                protocol = p
                                validationError = null
                                if (!isEdit) {
                                    if (p == Protocol.SSH && portText == "23") portText = "22"
                                    if (p == Protocol.TELNET && portText == "22") portText = "23"
                                }
                                if (p == Protocol.SERIAL) {
                                    detectedPorts = SerialTransport.listAvailablePorts()
                                    if (serialPort.isBlank()) {
                                        serialPort = detectedPorts.firstOrNull()?.systemPortPath ?: ""
                                    }
                                }
                            },
                            shape = SegmentedButtonDefaults.itemShape(index = idx, count = Protocol.entries.size),
                            label = { Text(p.displayName) }
                        )
                    }
                }

                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = { Text("会话名称（可选）") },
                    placeholder = { Text("留空则自动使用主机/串口名") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth()
                )

                when (protocol) {
                    Protocol.SSH, Protocol.TELNET -> {
                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp), modifier = Modifier.fillMaxWidth()) {
                            OutlinedTextField(
                                value = host,
                                onValueChange = { host = it; validationError = null },
                                label = { Text("主机 / IP") },
                                placeholder = { Text("192.168.1.10 或 host-alias") },
                                singleLine = true,
                                modifier = Modifier.weight(1f)
                            )
                            OutlinedTextField(
                                value = portText,
                                onValueChange = { portText = it.filter { ch -> ch.isDigit() }; validationError = null },
                                label = { Text("端口") },
                                singleLine = true,
                                modifier = Modifier.width(104.dp)
                            )
                        }

                        if (protocol == Protocol.SSH) {
                            OutlinedTextField(
                                value = username,
                                onValueChange = { username = it },
                                label = { Text("用户名（可选，留空走 ~/.ssh/config）") },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth()
                            )

                            OutlinedTextField(
                                value = password,
                                onValueChange = {
                                    password = it
                                    if (it.isNotEmpty()) clearSavedPassword = false
                                },
                                label = {
                                    Text(
                                        if (initial?.hasSavedPassword == true && !clearSavedPassword)
                                            "密码（已存于钥匙串，留空保持不变）"
                                        else
                                            "密码（可选，安全保存到系统钥匙串）"
                                    )
                                },
                                singleLine = true,
                                visualTransformation = if (showPassword) VisualTransformation.None else PasswordVisualTransformation(),
                                trailingIcon = {
                                    IconButton(onClick = { showPassword = !showPassword }) {
                                        Icon(
                                            if (showPassword) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility,
                                            contentDescription = "显示/隐藏密码"
                                        )
                                    }
                                },
                                modifier = Modifier.fillMaxWidth()
                            )

                            if (initial?.hasSavedPassword == true) {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    modifier = Modifier.fillMaxWidth()
                                ) {
                                    Text("清除已保存的钥匙串密码", style = MaterialTheme.typography.bodySmall)
                                    Switch(checked = clearSavedPassword, onCheckedChange = { clearSavedPassword = it })
                                }
                            }

                            OutlinedTextField(
                                value = identityFile,
                                onValueChange = { identityFile = it },
                                label = { Text("私钥路径（可选，如 ~/.ssh/id_ed25519）") },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth()
                            )

                            OutlinedTextField(
                                value = extraSshArgs,
                                onValueChange = { extraSshArgs = it },
                                label = { Text("附加 SSH 参数（可选，如 -J jumpbox）") },
                                singleLine = true,
                                modifier = Modifier.fillMaxWidth()
                            )
                        }
                    }

                    Protocol.SERIAL -> {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            OutlinedTextField(
                                value = serialPort,
                                onValueChange = { serialPort = it; validationError = null },
                                label = { Text("串口设备") },
                                placeholder = { Text("/dev/ttyUSB0 或 COM3") },
                                singleLine = true,
                                modifier = Modifier.weight(1f)
                            )
                            FilledTonalButton(onClick = {
                                detectedPorts = SerialTransport.listAvailablePorts()
                                if (serialPort.isBlank()) {
                                    serialPort = detectedPorts.firstOrNull()?.systemPortPath ?: ""
                                }
                            }) {
                                Icon(Icons.Rounded.Refresh, contentDescription = null, modifier = Modifier.size(16.dp))
                                Spacer(Modifier.width(4.dp))
                                Text("扫描")
                            }
                        }

                        if (detectedPorts.isNotEmpty()) {
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                detectedPorts.forEach { p ->
                                    FilterChip(
                                        selected = serialPort == p.systemPortPath,
                                        onClick = { serialPort = p.systemPortPath; validationError = null },
                                        label = { Text(p.systemPortPath) }
                                    )
                                }
                            }
                        }

                        Text("波特率", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            listOf(9600, 19200, 38400, 57600, 115200, 230400, 921600).forEach { b ->
                                FilterChip(
                                    selected = baudRate == b,
                                    onClick = { baudRate = b },
                                    label = { Text(b.toString()) }
                                )
                            }
                        }

                        Text("数据位 / 校验 / 停止位", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            listOf(7, 8).forEach { db ->
                                FilterChip(selected = dataBits == db, onClick = { dataBits = db }, label = { Text("${db} bit") })
                            }
                            SerialParity.entries.forEach { pr ->
                                FilterChip(selected = parity == pr, onClick = { parity = pr }, label = { Text(pr.label) })
                            }
                            listOf(1, 2).forEach { sb ->
                                FilterChip(selected = stopBits == sb, onClick = { stopBits = sb }, label = { Text("${sb} stop") })
                            }
                        }

                        Text("流控", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            SerialFlowControl.entries.forEach { fc ->
                                FilterChip(selected = flowControl == fc, onClick = { flowControl = fc }, label = { Text(fc.label) })
                            }
                        }

                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Text("本地回显 (Local Echo)", style = MaterialTheme.typography.bodyMedium)
                            Switch(checked = localEcho, onCheckedChange = { localEcho = it })
                        }
                    }
                }

                if (validationError != null) {
                    Text(
                        text = validationError!!,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error
                    )
                }
            }
        },
        confirmButton = {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilledTonalButton(onClick = { submit(connectNow = false) }) {
                    Text("仅保存")
                }
                Button(onClick = { submit(connectNow = true) }) {
                    Text("保存并连接")
                }
            }
        },
        dismissButton = {
            OutlinedButton(onClick = onDismiss) {
                Text("取消")
            }
        }
    )
}
