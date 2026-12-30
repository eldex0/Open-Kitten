package org.openkitten.browser

import android.app.Dialog
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.Window
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/** KittenBot Studio's Geist type and KittenCode palette, adapted to touch targets. */
internal class StudioStyle(private val context: Context) {
    val regular = context.resources.getFont(R.font.geist_regular)
    val bold = context.resources.getFont(R.font.geist_bold)
    val semibold = context.resources.getFont(R.font.geist_semibold)

    fun dp(value: Int): Int = (value * context.resources.displayMetrics.density + 0.5f).toInt()

    fun backdrop() = GradientDrawable(
        GradientDrawable.Orientation.TL_BR, intArrayOf(0xFF211733.toInt(), background, 0xFF132630.toInt()),
    )

    fun panel(fill: Int = surface, radius: Int = 16) = GradientDrawable().apply {
        setColor(fill)
        cornerRadius = dp(radius).toFloat()
        setStroke(dp(1), border)
    }

    fun label(value: CharSequence, size: Float, color: Int = text, weight: Typeface = regular) =
        TextView(context).apply {
            this.text = value
            textSize = size
            setTextColor(color)
            typeface = weight
        }

    fun button(value: CharSequence, primary: Boolean = false, action: () -> Unit) =
        Button(context).apply {
            text = value
            textSize = 14f
            typeface = semibold
            isAllCaps = false
            minWidth = 0
            minimumWidth = 0
            minimumHeight = dp(48)
            minHeight = dp(48)
            setPadding(dp(12), 0, dp(12), 0)
            val fill = if (primary) {
                GradientDrawable(
                    GradientDrawable.Orientation.TL_BR,
                    intArrayOf(0xFFEFE5FF.toInt(), 0xFFC0A7F2.toInt(), 0xFFA5E3D8.toInt()),
                ).apply {
                    cornerRadius = dp(24).toFloat()
                    setStroke(dp(1), 0xFFE6D9FC.toInt())
                }
            } else {
                panel(surface, 12)
            }
            setTextColor(ColorStateList(
                arrayOf(intArrayOf(-android.R.attr.state_enabled), intArrayOf()),
                intArrayOf(muted, if (primary) 0xFF201733.toInt() else StudioStyle.text),
            ))
            background = RippleDrawable(ColorStateList.valueOf(0x40C6B0FF), fill, null)
            setOnClickListener { action() }
        }

    /** Borderless toolbar glyph button, as in Safari's bottom bar. */
    fun icon(value: CharSequence, action: () -> Unit) =
        Button(context).apply {
            text = value
            textSize = 21f
            typeface = regular
            isAllCaps = false
            minWidth = 0
            minimumWidth = 0
            minHeight = 0
            minimumHeight = 0
            setPadding(0, 0, 0, 0)
            setTextColor(ColorStateList(
                arrayOf(intArrayOf(-android.R.attr.state_enabled), intArrayOf()),
                intArrayOf(muted, StudioStyle.text),
            ))
            background = RippleDrawable(ColorStateList.valueOf(0x33C6B0FF), null, null)
            setOnClickListener { action() }
        }

    fun dialog(title: CharSequence, populate: (LinearLayout, Dialog) -> Unit): Dialog {
        val dialog = Dialog(context)
        dialog.requestWindowFeature(Window.FEATURE_NO_TITLE)
        val panel = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(18), dp(16), dp(18), dp(16))
            background = this@StudioStyle.panel()
        }
        val header = LinearLayout(context).apply { gravity = Gravity.CENTER_VERTICAL }
        header.addView(label(title, 20f, weight = bold), LinearLayout.LayoutParams(0, -2, 1f))
        val dismiss = button("×") { dialog.dismiss() }.apply {
            contentDescription = context.getString(R.string.close_panel)
        }
        header.addView(dismiss, LinearLayout.LayoutParams(dp(48), dp(48)))
        panel.addView(header, LinearLayout.LayoutParams(-1, -2))

        val rows = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }
        populate(rows, dialog)
        val scroll = ScrollView(context).apply {
            isFillViewport = false
            addView(rows)
        }
        panel.addView(scroll, LinearLayout.LayoutParams(-1, -2))
        dialog.setContentView(panel)
        val metrics = context.resources.displayMetrics
        val available = metrics.heightPixels - dp(120)
        scroll.measure(
            View.MeasureSpec.makeMeasureSpec(metrics.widthPixels - dp(64), View.MeasureSpec.AT_MOST),
            View.MeasureSpec.makeMeasureSpec(available.coerceAtLeast(dp(96)), View.MeasureSpec.AT_MOST),
        )
        scroll.layoutParams.height = scroll.measuredHeight
        dialog.window?.apply {
            setBackgroundDrawable(ColorDrawable(Color.TRANSPARENT))
            setLayout(minOf(metrics.widthPixels - dp(32), dp(500)), -2)
        }
        return dialog
    }

    fun addRow(container: LinearLayout, view: View) {
        container.addView(view, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(8) })
    }

    fun row(title: CharSequence, detail: CharSequence?, active: Boolean, action: () -> Unit): View {
        val body = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = dp(52)
            setPadding(dp(12), dp(8), dp(12), dp(8))
            background = RippleDrawable(
                ColorStateList.valueOf(0x40C6B0FF), panel(if (active) selection else canvas, 12), null,
            )
            isFocusable = true
            setOnClickListener { action() }
        }
        body.addView(label(title, 15f, if (active) accent else text, semibold).apply {
            maxLines = 2
            ellipsize = TextUtils.TruncateAt.END
        })
        if (!detail.isNullOrBlank()) {
            body.addView(label(detail, 12f, muted).apply {
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.END
            })
        }
        return body
    }

    companion object {
        val background = 0xFF0B0C1A.toInt()
        val bar = 0xEE17172A.toInt()
        val urlField = 0xFF0F1023.toInt()
        val surface = 0xFF19192B.toInt()
        val canvas = 0xFF0F1023.toInt()
        val selection = 0xFF332D4C.toInt()
        val border = 0xFF2F2F41.toInt()
        val text = 0xFFFBFAFF.toInt()
        val muted = 0xFFC1C3D6.toInt()
        val purple = 0xFF9164ED.toInt()
        val accent = 0xFFC6B0FF.toInt()
        val mint = 0xFFA4FFDC.toInt()
    }
}
