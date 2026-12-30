package com.example.weighttracker

import android.graphics.Bitmap
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.MotionEvent
import android.view.View
import android.widget.Button
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import com.example.weighttracker.databinding.ActivityDoomBinding
import java.io.File

class DoomActivity : AppCompatActivity() {

    private external fun nativeLoadWad(path: String): Boolean

    private external fun nativeFrame(
        w: Int,
        h: Int,
        pixels: IntArray,
        input: Int,
        dt: Float
    ): Boolean

    private lateinit var binding: ActivityDoomBinding
    private var input = 0
    private var dragTurn = 0
    private var running = false
    private var lastFrameMs = 0L
    private val handler = Handler(Looper.getMainLooper())

    private val width = 480
    private val height = 360
    private lateinit var bitmap: Bitmap
    private lateinit var pixels: IntArray

    private val pickWad =
        registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
            if (uri == null) return@registerForActivityResult
            try {
                val target = wadFile()
                contentResolver.openInputStream(uri)?.use { input ->
                    target.outputStream().use { out -> input.copyTo(out) }
                }
                loadGame()
            } catch (e: Exception) {
                binding.txtDoomStatus.text = getString(R.string.doom_failed)
            }
        }

    private val frameRunnable = object : Runnable {
        override fun run() {
            if (!running) return
            val now = System.nanoTime() / 1_000_000
            val dt = (now - lastFrameMs).coerceIn(0, 50) / 1000f
            lastFrameMs = now
            if (nativeFrame(width, height, pixels, input or dragTurn, dt)) {
                bitmap.setPixels(pixels, 0, width, 0, 0, width, height)
                binding.imgGame.invalidate()
            }
            handler.postDelayed(this, 33)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        binding = ActivityDoomBinding.inflate(layoutInflater)
        setContentView(binding.root)

        bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        pixels = IntArray(width * height)
        binding.imgGame.setImageBitmap(bitmap)

        bindHold(binding.btnTurnL, INPUT_TURN_L)
        bindHold(binding.btnTurnR, INPUT_TURN_R)
        bindHold(binding.btnStrafeL, INPUT_STRAFE_L)
        bindHold(binding.btnFwd, INPUT_FWD)
        bindHold(binding.btnBack, INPUT_BACK)
        bindHold(binding.btnStrafeR, INPUT_STRAFE_R)
        bindHold(binding.btnFire, INPUT_FIRE)

        var lastX = 0f
        binding.imgGame.setOnTouchListener { _, event ->
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    lastX = event.x
                    true
                }
                MotionEvent.ACTION_MOVE -> {
                    val dx = event.x - lastX
                    lastX = event.x
                    dragTurn = when {
                        dx > 10f -> INPUT_TURN_R
                        dx < -10f -> INPUT_TURN_L
                        else -> 0
                    }
                    true
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    dragTurn = 0
                    true
                }
                else -> false
            }
        }

        binding.btnExit.setOnClickListener { finish() }
        binding.btnPickWad.setOnClickListener {
            pickWad.launch(arrayOf("*/*"))
        }

        loadGame()
    }

    override fun onDestroy() {
        running = false
        handler.removeCallbacks(frameRunnable)
        super.onDestroy()
    }

    private fun wadFile(): File = File(filesDir, "doom2.wad")

    private fun loadGame() {
        val target = wadFile()
        if (!target.exists()) {
            try {
                assets.open("doom2.wad").use { input ->
                    target.outputStream().use { out -> input.copyTo(out) }
                }
            } catch (e: Exception) {
                // Ассета нет — попросим выбрать файл ниже.
            }
        }
        if (target.exists() && nativeLoadWad(target.absolutePath)) {
            binding.txtDoomStatus.text = getString(R.string.doom_ready)
            binding.btnPickWad.visibility = View.GONE
            if (!running) {
                running = true
                lastFrameMs = System.nanoTime() / 1_000_000
                handler.post(frameRunnable)
            }
        } else {
            binding.txtDoomStatus.text = getString(R.string.doom_no_wad)
            binding.btnPickWad.visibility = View.VISIBLE
        }
    }

    private fun bindHold(button: Button, bit: Int) {
        button.setOnTouchListener { view, event ->
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    input = input or bit
                    view.isPressed = true
                    true
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    input = input and bit.inv()
                    view.isPressed = false
                    true
                }
                else -> true
            }
        }
    }

    companion object {
        init {
            System.loadLibrary("weighttracker")
        }

        private const val INPUT_FWD = 1
        private const val INPUT_BACK = 2
        private const val INPUT_STRAFE_L = 4
        private const val INPUT_STRAFE_R = 8
        private const val INPUT_TURN_L = 16
        private const val INPUT_TURN_R = 32
        private const val INPUT_FIRE = 64
    }
}
