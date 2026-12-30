package com.payangar.socle.vendor.gui.game;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.AbstractWidget;
import net.minecraft.network.chat.Component;

/** The game's widget, drawn by {@link #drawWidget} whatever the Minecraft version. */
public abstract class GameWidget extends AbstractWidget {
    protected GameWidget(int x, int y, int width, int height, Component message) {
        super(x, y, width, height, message);
    }

    /** Draws the widget at its place. */
    protected abstract void drawWidget(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick);

    @Override
    protected final void extractWidgetRenderState(GuiGraphicsExtractor g) {
        drawWidget(g, g.mouseX(), g.mouseY(), g.partialTicks());
    }
}
