package com.mukutist.termuxagy.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.InsertDriveFile
import androidx.compose.material.icons.rounded.ArrowUpward
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import com.mukutist.termuxagy.model.FsListDto
import com.mukutist.termuxagy.ui.theme.RgMonoFont
import com.mukutist.termuxagy.ui.theme.RgPalette

@Composable
fun WorkspacePickerDialog(
    listing: FsListDto?,
    termuxHome: String,
    onNavigate: (String?) -> Unit,
    onSelectWorkspace: (String) -> Unit,
    onDismiss: () -> Unit
) {
    Dialog(onDismissRequest = onDismiss) {
        Surface(
            color = RgPalette.BgElevated,
            shape = RoundedCornerShape(16.dp),
            border = androidx.compose.foundation.BorderStroke(1.dp, RgPalette.BorderCard),
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(
                modifier = Modifier.padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text("Select Termux Workspace", color = RgPalette.TextPrimary, fontWeight = FontWeight.SemiBold, fontSize = 15.sp)
                    IconButton(onClick = onDismiss, modifier = Modifier.size(28.dp)) {
                        Icon(Icons.Rounded.Close, contentDescription = "Close", tint = RgPalette.TextMuted)
                    }
                }

                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(
                        selected = false,
                        onClick = { onNavigate(termuxHome) },
                        label = { Text("HOME", fontSize = 11.5.sp) },
                        colors = FilterChipDefaults.filterChipColors(labelColor = RgPalette.TextSecondary)
                    )
                    FilterChip(
                        selected = false,
                        onClick = { onNavigate("/sdcard") },
                        label = { Text("/sdcard", fontSize = 11.5.sp) },
                        colors = FilterChipDefaults.filterChipColors(labelColor = RgPalette.TextSecondary)
                    )
                }

                Text(
                    text = listing?.currentPath ?: termuxHome,
                    color = RgPalette.TextCode,
                    fontSize = 11.5.sp,
                    fontFamily = RgMonoFont,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis
                )

                LazyColumn(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 180.dp, max = 300.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(RgPalette.BgCanvas)
                        .border(1.dp, RgPalette.BorderSubtle, RoundedCornerShape(10.dp))
                        .padding(6.dp),
                    verticalArrangement = Arrangement.spacedBy(2.dp)
                ) {
                    val parent = listing?.parentPath
                    if (parent != null) {
                        item("..parent") {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(8.dp))
                                    .clickable { onNavigate(parent) }
                                    .padding(horizontal = 8.dp, vertical = 8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp)
                            ) {
                                Icon(Icons.Rounded.ArrowUpward, contentDescription = null, tint = RgPalette.TextMuted, modifier = Modifier.size(16.dp))
                                Text("..", color = RgPalette.TextSecondary, fontFamily = RgMonoFont, fontSize = 13.sp)
                            }
                        }
                    }

                    val entries = listing?.entries.orEmpty()
                    items(entries, key = { it.path }) { entry ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(8.dp))
                                .clickable(enabled = entry.isDir) {
                                    if (entry.isDir) onNavigate(entry.path)
                                }
                                .padding(horizontal = 8.dp, vertical = 7.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            Icon(
                                imageVector = if (entry.isDir) Icons.Rounded.Folder else Icons.AutoMirrored.Rounded.InsertDriveFile,
                                contentDescription = null,
                                tint = if (entry.isDir) RgPalette.AccentAmber else RgPalette.TextMuted,
                                modifier = Modifier.size(16.dp)
                            )
                            Text(
                                text = entry.name,
                                color = if (entry.isDir) RgPalette.TextPrimary else RgPalette.TextMuted,
                                fontSize = 13.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                        }
                    }
                }

                val chosen = listing?.currentPath ?: termuxHome
                Button(
                    onClick = {
                        onSelectWorkspace(chosen)
                        onDismiss()
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = RgPalette.AccentBlue, contentColor = Color.White),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text("Use This Folder")
                }
            }
        }
    }
}
