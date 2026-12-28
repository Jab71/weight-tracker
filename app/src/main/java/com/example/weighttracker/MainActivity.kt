package com.example.weighttracker

import android.os.Bundle
import android.widget.LinearLayout
import android.widget.TextView
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import androidx.appcompat.app.AppCompatDelegate
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.example.weighttracker.databinding.ActivityMainBinding
import com.example.weighttracker.databinding.DialogAddWeightBinding
import com.google.android.material.card.MaterialCardView
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

class MainActivity : AppCompatActivity() {

    private lateinit var binding: ActivityMainBinding

    /** Запись веса в файл на стороне Rust. Возвращает false при невалидном весе. */
    private external fun nativeAddRecord(
        dir: String,
        date: String,
        time: String,
        weight: String,
        unit: String
    ): Boolean

    /** Все записи одной строкой (записи разделены \n), пустая строка если файла ещё нет. */
    private external fun nativeLoadRecords(dir: String): String?

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        AppCompatDelegate.setDefaultNightMode(AppCompatDelegate.MODE_NIGHT_NO)
        super.onCreate(savedInstanceState)
        binding = ActivityMainBinding.inflate(layoutInflater)
        setContentView(binding.root)
        ViewCompat.setOnApplyWindowInsetsListener(binding.root) { view, insets ->
            val bars = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.ime()
            )
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            insets
        }

        binding.btnAddMain.setOnClickListener { showAddDialog() }
        loadNotes()
    }

    private fun showAddDialog() {
        val dialogBinding = DialogAddWeightBinding.inflate(layoutInflater)
        val now = Date()
        val date = SimpleDateFormat("dd.MM.yyyy", Locale.US).format(now)
        val time = SimpleDateFormat("HH:mm:ss", Locale.US).format(now)
        dialogBinding.txtDateTime.text = "$date  $time"
        dialogBinding.unitToggle.check(R.id.unitKg)

        val dialog = MaterialAlertDialogBuilder(this)
            .setView(dialogBinding.root)
            .create()

        dialogBinding.btnSave.setOnClickListener {
            val weight = dialogBinding.inputWeight.text?.toString()?.trim().orEmpty()
            val unit =
                if (dialogBinding.unitToggle.checkedButtonId == R.id.unitLbs) "lb" else "kg"
            val saved = weight.isNotEmpty() && nativeAddRecord(
                filesDir.absolutePath, date, time, weight, unit
            )
            if (saved) {
                dialog.dismiss()
                loadNotes()
            } else {
                dialogBinding.inputLayout.error = "Введите вес"
            }
        }

        dialog.show()
        dialogBinding.inputWeight.requestFocus()
    }

    private fun loadNotes() {
        binding.notesContainer.removeAllViews()
        val content = nativeLoadRecords(filesDir.absolutePath).orEmpty()
        val density = resources.displayMetrics.density
        val padding16 = (16 * density).toInt()
        content.lineSequence()
            .filter { it.isNotBlank() }
            .forEach { line ->
                val card = MaterialCardView(this).apply {
                    setCardBackgroundColor(
                        ContextCompat.getColor(this@MainActivity, R.color.surface)
                    )
                    cardElevation = 0f
                    useCompatPadding = false
                    radius = 12 * density
                    strokeWidth = (1 * density).toInt()
                    strokeColor =
                        ContextCompat.getColor(this@MainActivity, R.color.outline)
                }
                val item = TextView(this).apply {
                    text = line
                    setTextAppearance(
                        this@MainActivity,
                        com.google.android.material.R.style.TextAppearance_Material3_BodyLarge
                    )
                    setTextColor(ContextCompat.getColor(this@MainActivity, R.color.on_surface))
                    setPadding(padding16, padding16, padding16, padding16)
                }
                card.addView(item)
                val params = LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT,
                    LinearLayout.LayoutParams.WRAP_CONTENT
                )
                params.bottomMargin = padding16
                binding.notesContainer.addView(card, params)
            }
    }

    companion object {
        init {
            System.loadLibrary("weighttracker")
        }
    }
}
