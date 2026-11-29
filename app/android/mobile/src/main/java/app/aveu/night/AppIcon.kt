package app.aveu.night

import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager

/** The two launcher icon choices. Exactly one alias is enabled. */
enum class AppIcon(
    val alias: String,
    val iconRes: Int,
    val labelRes: Int,
) {
    Default("LauncherDefault", R.mipmap.ic_launcher, R.string.app_icon_black_on_white),
    Dark("LauncherDefaultDark", R.mipmap.ic_aveu_dark, R.string.app_icon_white_on_black);

    private fun component(context: Context) = launcherComponent(context, alias)

    private fun isDeclared(context: Context): Boolean =
        runCatching {
            context.packageManager.getActivityInfo(component(context), PackageManager.MATCH_DISABLED_COMPONENTS)
        }.isSuccess

    companion object {
        private val activityPackage = MainActivity::class.java.name.substringBeforeLast('.')
        private val retiredAliases = listOf(
            "LauncherLight",
            "LauncherDefaultSymbol",
            "LauncherChristmas",
            "LauncherChristmasSymbol",
            "LauncherNeonMiami",
            "LauncherNeonMiamiSymbol",
        )

        private fun launcherComponent(context: Context, alias: String) =
            ComponentName(context.packageName, "$activityPackage.$alias")

        fun current(context: Context): AppIcon {
            val pm = context.packageManager
            return entries.firstOrNull {
                it.isDeclared(context) && pm.getComponentEnabledSetting(it.component(context)) ==
                    PackageManager.COMPONENT_ENABLED_STATE_ENABLED
            } ?: Default
        }

        /** Enable the new alias first so the launcher always has an entry. */
        fun apply(context: Context, icon: AppIcon) {
            val pm = context.packageManager
            if (!icon.isDeclared(context)) return
            pm.setComponentEnabledSetting(
                icon.component(context),
                PackageManager.COMPONENT_ENABLED_STATE_ENABLED,
                PackageManager.DONT_KILL_APP,
            )
            entries.filter { it != icon }.forEach {
                pm.setComponentEnabledSetting(
                    it.component(context),
                    PackageManager.COMPONENT_ENABLED_STATE_DISABLED,
                    PackageManager.DONT_KILL_APP,
                )
            }
            retiredAliases.forEach { alias ->
                val retired = launcherComponent(context, alias)
                if (runCatching {
                        pm.getActivityInfo(retired, PackageManager.MATCH_DISABLED_COMPONENTS)
                    }.isSuccess
                ) {
                    pm.setComponentEnabledSetting(
                        retired,
                        PackageManager.COMPONENT_ENABLED_STATE_DISABLED,
                        PackageManager.DONT_KILL_APP,
                    )
                }
            }
        }

        /** Remove launcher choices saved by older installs. */
        fun normalizeLegacy(context: Context) {
            if (entries.none { it.isDeclared(context) }) return
            val selected = current(context)
            apply(context, selected)
        }
    }
}
