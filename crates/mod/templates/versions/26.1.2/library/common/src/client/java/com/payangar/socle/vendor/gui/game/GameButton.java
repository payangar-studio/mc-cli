package com.payangar.socle.vendor.gui.game;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.Button;
import net.minecraft.network.chat.Component;

/** The game's button, drawn by {@link #drawButton} whatever the Minecraft version. */
public abstract class GameButton extends Button {
    protected GameButton(int x, int y, int width, int height, Component message, OnPress onPress) {
        super(x, y, width, height, message, onPress, DEFAULT_NARRATION);
    }

    /** Draws the button at its place. */
    protected abstract void drawButton(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick);

    @Override
    protected final void extractContents(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
        drawButton(g, mouseX, mouseY, partialTick);
    }
}
