package com.payangar.socle.vendor.gui.game;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;

/**
 * The game's screen, drawn by {@link #drawBackground} then {@link #drawScreen} whatever the
 * Minecraft version.
 */
public abstract class GameScreen extends Screen {
    protected GameScreen(Component title) {
        super(title);
    }

    /** Draws what is behind the widgets. */
    protected abstract void drawBackground(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick);

    /** Draws the widgets, with {@link #drawWidgets}, and what goes over the background with them. */
    protected abstract void drawScreen(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick);

    /** Draws the screen's widgets. Unless {@code hoverable}, none sees the mouse. */
    protected final void drawWidgets(
            GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick, boolean hoverable) {
        if (hoverable) {
            super.extractRenderState(g);
        } else {
            g.extractWithoutMouse(() -> super.extractRenderState(g));
        }
    }

    @Override
    public final void extractBackground(GuiGraphicsExtractor g) {
        drawBackground(g, g.mouseX(), g.mouseY(), g.partialTicks());
    }

    @Override
    public final void extractRenderState(GuiGraphicsExtractor g) {
        drawScreen(g, g.mouseX(), g.mouseY(), g.partialTicks());
    }
}
