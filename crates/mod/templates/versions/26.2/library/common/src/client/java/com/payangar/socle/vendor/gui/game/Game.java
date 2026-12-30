package com.payangar.socle.vendor.gui.game;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.AbstractWidget;
import net.minecraft.client.gui.screens.Screen;

/** What the kit asks of the game's interface, where the calls differ between Minecraft versions. */
public final class Game {
    private Game() {}

    /** The screen shown, or {@code null} in the game. */
    public static Screen screen() {
        return Minecraft.getInstance().gui.screen();
    }

    /** Shows {@code screen}, or the game for {@code null}. */
    public static void setScreen(Screen screen) {
        Minecraft.getInstance().gui.setScreen(screen);
    }

    /**
     * Draws {@code widget}, the game's or the kit's, inside another one. {@code mouseX} and {@code
     * mouseY} are those the caller was given: the game may read them from {@code g} instead.
     */
    public static void draw(AbstractWidget widget, GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
        widget.extractRenderState(g, mouseX, mouseY, partialTick);
    }

    public static boolean isVisible(AbstractWidget widget) {
        return widget.visible;
    }

    public static void setVisible(AbstractWidget widget, boolean visible) {
        widget.visible = visible;
    }
}
