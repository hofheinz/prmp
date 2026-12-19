package io.github.hofheinz.prmp.ui.pairing

import androidx.activity.compose.LocalActivity
import androidx.core.app.ActivityCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import io.github.hofheinz.prmp.ui.openAppSettings
import android.Manifest
import android.content.pm.PackageManager
import android.util.Log
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.NotFoundException
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import io.github.hofheinz.prmp.R
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Decodes QR codes from camera frames (the luminance plane), using ZXing.
 * Kept free of Android UI so it can be unit-tested.
 */
class QrDecoder {
    private val reader = MultiFormatReader().apply {
        setHints(
            mapOf(
                DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
                DecodeHintType.TRY_HARDER to true,
            ),
        )
    }

    /** [y]: luminance rows of [rowStride] bytes; returns the text or null. */
    fun decode(y: ByteArray, rowStride: Int, width: Int, height: Int): String? {
        val source = PlanarYUVLuminanceSource(y, rowStride, height, 0, 0, width, height, false)
        for (s in listOf(source, source.invert())) {
            try {
                return reader.decodeWithState(BinaryBitmap(HybridBinarizer(s))).text
            } catch (_: NotFoundException) {
            } catch (e: Exception) {
                // Checksum/format errors on a blurry frame: try the next one.
            } finally {
                reader.reset()
            }
        }
        return null
    }
}

private fun ImageProxy.luminance(): Triple<ByteArray, Int, Int> {
    val plane = planes[0]
    val stride = plane.rowStride
    val buf = plane.buffer.duplicate().apply { rewind() }
    // The last row may be shorter than the stride; pad to stride × height.
    val out = ByteArray(stride * height)
    buf.get(out, 0, minOf(buf.remaining(), out.size))
    return Triple(out, stride, width)
}

/**
 * Full-screen camera view that returns the first QR code it sees. Asks for
 * the camera permission itself; everything runs inside the app, so it does
 * not depend on a Play services module being installed.
 */
@Composable
fun QrScannerDialog(onResult: (String) -> Unit, onDismiss: () -> Unit) {
    val ctx = LocalContext.current
    var granted by remember {
        mutableStateOf(ContextCompat.checkSelfPermission(ctx, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED)
    }
    var denied by remember { mutableStateOf(false) }
    // Refused for good ("don't ask again", or twice): Android no longer asks,
    // so the button opens the app's settings instead.
    var blocked by remember { mutableStateOf(false) }
    var cameraError by remember { mutableStateOf<String?>(null) }
    val activity = LocalActivity.current
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        granted = ok
        denied = !ok
        blocked = !ok && activity != null &&
            !ActivityCompat.shouldShowRequestPermissionRationale(activity, Manifest.permission.CAMERA)
    }
    LaunchedEffect(Unit) { if (!granted) ask.launch(Manifest.permission.CAMERA) }
    // Back from the app's settings: the camera may be allowed now.
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) {
        if (!granted && ContextCompat.checkSelfPermission(ctx, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
            granted = true
        }
    }

    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Box(Modifier.fillMaxSize().background(Color.Black)) {
            when {
                granted && cameraError == null -> {
                    CameraPreview(onResult, onError = { cameraError = it })
                    Box(
                        Modifier.align(Alignment.Center).size(260.dp)
                            .border(3.dp, Color.White.copy(alpha = 0.8f), RoundedCornerShape(16.dp)),
                    )
                    Text(
                        stringResource(R.string.scan_hint),
                        color = Color.White,
                        textAlign = TextAlign.Center,
                        modifier = Modifier.align(Alignment.TopCenter).safeDrawingPadding().padding(24.dp),
                    )
                }
                else -> Column(
                    Modifier.align(Alignment.Center).padding(32.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Text(
                        cameraError ?: stringResource(
                            when {
                                blocked -> R.string.scan_permission_blocked
                                denied -> R.string.scan_permission_denied
                                else -> R.string.scan_permission
                            },
                        ),
                        color = Color.White,
                        textAlign = TextAlign.Center,
                        style = MaterialTheme.typography.bodyLarge,
                    )
                    if (!granted) {
                        Button(
                            onClick = { if (blocked) openAppSettings(ctx) else ask.launch(Manifest.permission.CAMERA) },
                            modifier = Modifier.padding(top = 16.dp),
                        ) {
                            Text(stringResource(if (blocked) R.string.action_open_app_settings else R.string.scan_allow_camera))
                        }
                    }
                }
            }
            TextButton(
                onClick = onDismiss,
                modifier = Modifier.align(Alignment.BottomCenter).safeDrawingPadding().padding(24.dp),
            ) { Text(stringResource(R.string.action_cancel), color = Color.White) }
        }
    }
}

@Composable
private fun CameraPreview(onResult: (String) -> Unit, onError: (String) -> Unit) {
    val ctx = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val result by rememberUpdatedState(onResult)
    val error by rememberUpdatedState(onError)
    val executor = remember { Executors.newSingleThreadExecutor() }
    val done = remember { AtomicBoolean(false) }
    val view = remember { PreviewView(ctx).apply { scaleType = PreviewView.ScaleType.FILL_CENTER } }
    val errorText = stringResource(R.string.scan_camera_error)

    DisposableEffect(owner) {
        val future = ProcessCameraProvider.getInstance(ctx)
        var provider: ProcessCameraProvider? = null
        future.addListener({
            try {
                val p = future.get().also { provider = it }
                val preview = Preview.Builder().build().also { it.surfaceProvider = view.surfaceProvider }
                val decoder = QrDecoder()
                val analysis = ImageAnalysis.Builder()
                    .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                    .build()
                analysis.setAnalyzer(executor) { img ->
                    img.use {
                        if (done.get()) return@use
                        val (y, stride, w) = it.luminance()
                        val text = decoder.decode(y, stride, w, it.height) ?: return@use
                        if (done.compareAndSet(false, true)) {
                            ContextCompat.getMainExecutor(ctx).execute { result(text) }
                        }
                    }
                }
                p.unbindAll()
                val camera = if (p.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA)) {
                    CameraSelector.DEFAULT_BACK_CAMERA
                } else {
                    CameraSelector.DEFAULT_FRONT_CAMERA
                }
                p.bindToLifecycle(owner, camera, preview, analysis)
            } catch (e: Exception) {
                Log.e("prmp", "cannot start the camera", e)
                error(errorText.format(e.message ?: e.toString()))
            }
        }, ContextCompat.getMainExecutor(ctx))
        onDispose {
            provider?.unbindAll()
            executor.shutdown()
        }
    }
    AndroidView({ view }, Modifier.fillMaxSize())
}
