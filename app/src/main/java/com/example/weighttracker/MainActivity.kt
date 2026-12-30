package com.example.weighttracker

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.widget.LinearLayout
import android.view.animation.AnimationUtils
import android.widget.TextView
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import androidx.appcompat.app.AppCompatDelegate
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.widget.TextViewCompat
import com.example.weighttracker.databinding.ActivityMainBinding
import com.example.weighttracker.databinding.DialogAddWeightBinding
import android.graphics.Typeface
import com.google.android.material.card.MaterialCardView
import com.google.android.material.color.DynamicColors
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import com.google.android.material.shape.RelativeCornerSize
import com.google.android.material.shape.ShapeAppearanceModel
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** Строка поля заметки: дата и вес с единицей, без точного времени. */
internal fun displayLine(line: String): String {
    val parts = line.split(" ").filter { it.isNotBlank() }
    return if (parts.size >= 4) parts[0] + " | " + parts[2] + " " + parts[3] else line
}

/** Приводит ввод веса к формату с точкой (русская клавиатура ставит запятую). */
internal fun normalizeWeight(raw: String): String = raw.trim().replace(',', '.')

class MainActivity : AppCompatActivity() {

    private lateinit var binding: ActivityMainBinding
    private var addDialog: androidx.appcompat.app.AlertDialog? = null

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

    /** Удаляет запись по индексу в файле на стороне Rust. */
    private external fun nativeDeleteRecord(dir: String, index: Int): Boolean

    /** Заменяет запись по индексу на стороне Rust. */
    private external fun nativeUpdateRecord(
        dir: String,
        index: Int,
        date: String,
        time: String,
        weight: String,
        unit: String
    ): Boolean

    override fun onCreate(savedInstanceState: Bundle?) {
        DynamicColors.applyToActivityIfAvailable(this)
        enableEdgeToEdge()
        AppCompatDelegate.setDefaultNightMode(AppCompatDelegate.MODE_NIGHT_FOLLOW_SYSTEM)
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
        binding.btnDoom.setOnClickListener {
            startActivity(Intent(this, DoomActivity::class.java))
        }
        loadNotes()
    }

    private fun showAddDialog() {
        val now = Date()
        val date = SimpleDateFormat("dd.MM.yyyy", Locale.US).format(now)
        val time = SimpleDateFormat("HH:mm:ss", Locale.US).format(now)
        showWeightDialog(null, date, time, "", "kg")
    }

    private fun showEditDialog(index: Int, line: String) {
        val parts = line.split(" ").filter { it.isNotBlank() }
        showWeightDialog(
            index,
            parts.getOrElse(0) { "" },
            parts.getOrElse(1) { "" },
            parts.getOrElse(2) { "" },
            parts.getOrElse(3) { "kg" }
        )
    }

    private fun showWeightDialog(
        index: Int?,
        date: String,
        time: String,
        initialWeight: String,
        initialUnit: String
    ) {
        if (isFinishing || isDestroyed || addDialog?.isShowing() == true) return
        val dialogBinding = DialogAddWeightBinding.inflate(layoutInflater)
        dialogBinding.txtDateTime.text = getString(R.string.datetime_format, date, time)
        dialogBinding.unitToggle.check(
            if (initialUnit == "lb") R.id.unitLbs else R.id.unitKg
        )
        dialogBinding.inputWeight.setText(initialWeight)

        val dialog = MaterialAlertDialogBuilder(this)
            .setView(dialogBinding.root)
            .create()
        addDialog = dialog

        dialogBinding.btnDelete.visibility =
            if (index == null) android.view.View.GONE else android.view.View.VISIBLE
        dialogBinding.btnDelete.setOnClickListener {
            dialogBinding.btnDelete.isEnabled = false
            if (index != null && nativeDeleteRecord(filesDir.absolutePath, index)) {
                dialog.dismiss()
                loadNotes()
            } else {
                dialogBinding.btnDelete.isEnabled = true
            }
        }

        dialogBinding.btnSave.setOnClickListener {
            dialogBinding.btnSave.isEnabled = false
            val weight = normalizeWeight(dialogBinding.inputWeight.text?.toString().orEmpty())
            val unit =
                if (dialogBinding.unitToggle.checkedButtonId == R.id.unitLbs) "lb" else "kg"
            val saved = weight.isNotEmpty() && if (index == null) {
                nativeAddRecord(filesDir.absolutePath, date, time, weight, unit)
            } else {
                nativeUpdateRecord(filesDir.absolutePath, index, date, time, weight, unit)
            }
            if (saved) {
                dialog.dismiss()
                loadNotes()
            } else {
                dialogBinding.btnSave.isEnabled = true
                dialogBinding.inputLayout.error = getString(R.string.enter_weight)
            }
        }

        dialog.show()
        dialogBinding.inputWeight.requestFocus()
        dialogBinding.inputWeight.setSelection(initialWeight.length)
    }

    private fun noteTextView(value: String): TextView = TextView(this).apply {
        text = value
        TextViewCompat.setTextAppearance(
            this,
            com.google.android.material.R.style.TextAppearance_Material3_BodyLarge
        )
        setTextColor(Color.parseColor("#5C2A26"))
        textSize = 20f
        typeface = Typeface.create("sans-serif-black", Typeface.NORMAL)
    }

    private fun loadNotes() {
        binding.notesContainer.removeAllViews()
        val content = nativeLoadRecords(filesDir.absolutePath).orEmpty()
        val density = resources.displayMetrics.density
        val padding16 = (16 * density).toInt()
        val records = content.lineSequence().filter { it.isNotBlank() }.toList()
        records.forEachIndexed { index, line ->
            val card = MaterialCardView(this).apply {
                setCardBackgroundColor(Color.parseColor("#F4B3A8"))
                cardElevation = 0f
                useCompatPadding = false
                isClickable = true
                isFocusable = true
                strokeWidth = density.toInt()
                strokeColor = Color.parseColor("#8A5F58")
                shapeAppearanceModel = ShapeAppearanceModel.builder()
                    .setAllCornerSizes(RelativeCornerSize(0.5f))
                    .build()
            }
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = android.view.Gravity.CENTER_VERTICAL
                setPadding(
                    (24 * density).toInt(),
                    (24 * density).toInt(),
                    (20 * density).toInt(),
                    (24 * density).toInt()
                )
            }
            row.addView(
                noteTextView(displayLine(line)),
                LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            )
            card.addView(row)
            card.setOnClickListener { showEditDialog(index, line) }
            val params = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
            params.bottomMargin = padding16
            binding.notesContainer.addView(card, params)
        }
        binding.notesContainer.layoutAnimation =
            AnimationUtils.loadLayoutAnimation(this, R.anim.layout_animation_fade_slide)
        binding.notesContainer.scheduleLayoutAnimation()
    }

    companion object {
        init {
            System.loadLibrary("weighttracker")
        }
    }
}
