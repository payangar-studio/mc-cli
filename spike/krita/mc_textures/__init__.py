"""Spike: Krita plugin for Minecraft textures.

- A docker listing the vanilla textures, with a bilingual search; a texture
  dragged onto the canvas opens Krita's own drop menu (layer, reference...).
- A local socket through which the CLI drives Krita, one JSON command per line,
  one JSON reply per line.

FIXME: fake. Version and paths hard-coded, no protocol versioning, no auth on
the socket beyond its file permissions.
"""

import json
import os
import sys
from pathlib import Path

import krita
from krita import DockWidget, DockWidgetFactory, DockWidgetFactoryBase, Extension, InfoObject, Krita

try:
    from PyQt6.QtCore import QPoint, QByteArray, QMimeData, QSize, Qt, QTimer, QUrl
    from PyQt6.QtGui import QPainter, QIcon, QImage, QPixmap
    from PyQt6.QtNetwork import QLocalServer
    from PyQt6.QtWidgets import QApplication, QLabel, QLineEdit, QListView, QListWidget, QListWidgetItem, QVBoxLayout, QWidget
except ImportError:
    from PyQt5.QtCore import QPoint, QByteArray, QMimeData, QSize, Qt, QTimer, QUrl
    from PyQt5.QtGui import QPainter, QIcon, QImage, QPixmap
    from PyQt5.QtNetwork import QLocalServer
    from PyQt5.QtWidgets import QApplication, QLabel, QLineEdit, QListView, QListWidget, QListWidgetItem, QVBoxLayout, QWidget

sys.path.insert(0, os.path.dirname(__file__))
from search import search  # noqa: E402

VERSION = "26.3"  # FIXME: fake, comes from the project
ROOT = Path.home() / ".cache" / "mc-textures" / VERSION
SOCKET = os.path.join(os.environ.get("XDG_RUNTIME_DIR", "/tmp"), "mc-textures-krita.sock")


# ---------------------------------------------------------------- commands

def _image_bytes(img):
    img = img.convertToFormat(QImage.Format.Format_ARGB32)
    ptr = img.constBits()
    ptr.setsize(img.sizeInBytes())
    return img, QByteArray(bytes(ptr))


def _doc():
    doc = Krita.instance().activeDocument()
    if doc is None:
        raise RuntimeError("no open document")
    return doc


PIXEL_PRESET = "u) Pixel Art"


def _pixel_art(doc):
    """Ready to draw: pixel brush at 1 px, a grid on every pixel, zoomed to fit."""
    app = Krita.instance()
    view = app.activeWindow().activeView()
    preset = app.resources("preset").get(PIXEL_PRESET)
    if preset:
        view.setCurrentBrushPreset(preset)
    view.setBrushSize(1.0)
    grid = krita.GridConfig()
    grid.setSpacing(QPoint(1, 1))
    grid.setSubdivision(1)
    grid.setVisible(True)
    doc.setGridConfig(grid)
    # Fit, then zoom out once Krita has applied the fit, to leave room on the
    # right for the references.
    app.action("zoom_to_fit").trigger()
    zoom_out = app.action("view_zoom_out")
    QTimer.singleShot(200, zoom_out.trigger)
    QTimer.singleShot(300, zoom_out.trigger)
    # Show the texture docker.
    for dock in app.activeWindow().dockers():
        if dock.objectName() == "mc_textures_docker":
            dock.show()
            dock.raise_()
    return {"preset": preset.name() if preset else None, "brush_size": view.brushSize(),
            "grid": doc.gridConfig().visible()}


def cmd_new(path, width=16, height=16):
    app = Krita.instance()
    doc = app.createDocument(width, height, Path(path).stem, "RGBA", "U8", "", 72.0)
    layer = doc.topLevelNodes()[0]
    layer.setName("texture")
    app.activeWindow().addView(doc)
    setup = _pixel_art(doc)
    # Save only once the view and its background jobs (thumbnails) are done.
    doc.waitForDone()
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    doc.setBatchmode(True)
    doc.saveAs(path)
    doc.setBatchmode(False)
    return {"document": path, **setup}


def cmd_open(path):
    app = Krita.instance()
    doc = app.openDocument(path)
    app.activeWindow().addView(doc)
    return {"document": path, **_pixel_art(doc)}


def cmd_layer(png, name=None):
    doc = _doc()
    img, data = _image_bytes(QImage(png))
    node = doc.createNode(name or Path(png).stem, "paintlayer")
    node.setPixelData(data, 0, 0, img.width(), img.height())
    doc.rootNode().addChildNode(node, None)
    doc.refreshProjection()
    doc.waitForDone()
    return {"layer": node.name()}


GAP = 4  # pixels between the canvas and the references, and between references
_references = {}  # document file -> number of references placed by the CLI


def cmd_reference(png):
    doc = _doc()
    # paste_as_reference always lands at the image origin, over the canvas.
    # Pad the image with transparent pixels so that the visible part sits to
    # the right of the canvas, references stacked downwards.
    # FIXME: fake. The reference box includes the padding.
    img = QImage(png)
    n = _references.get(doc.fileName(), 0)
    x, y = doc.width() + GAP, n * (img.height() + GAP)
    padded = QImage(x + img.width(), y + img.height(), QImage.Format.Format_ARGB32)
    padded.fill(0)
    painter = QPainter(padded)
    painter.drawImage(x, y, img)
    painter.end()
    _references[doc.fileName()] = n + 1
    QApplication.clipboard().setImage(padded)
    # Pasting an image without a colour profile opens a modal question; the
    # vanilla textures are sRGB, so accept its default answer.
    QTimer.singleShot(0, _accept_profile_dialog)
    Krita.instance().action("paste_as_reference").trigger()
    return {"reference": png}


def _accept_profile_dialog():
    for w in QApplication.topLevelWidgets():
        if w.isVisible() and w.metaObject().className() == "KisDlgMissingColorProfile":
            w.accept()
            return
    QTimer.singleShot(50, _accept_profile_dialog)


def cmd_explore(filter=""):
    # FIXME: fake, spike exploration of the API the pixel-art setup needs.
    import krita
    presets = Krita.instance().resources("preset")
    return {
        "preset_count": len(presets),
        "presets": [n for n in presets if filter.lower() in n.lower()],
        "gridconfig": [a for a in dir(getattr(krita, "GridConfig", object)) if not a.startswith("_")],
        "view": [a for a in dir(krita.View) if not a.startswith("_")],
    }


def cmd_screenshot(png):
    # FIXME: fake, spike verification: grab Krita's main window.
    ok = Krita.instance().activeWindow().qwindow().grab().save(png)
    return {"screenshot": ok}


def cmd_save():
    doc = _doc()
    doc.setBatchmode(True)
    ok = doc.save()
    doc.setBatchmode(False)
    return {"saved": ok, "document": doc.fileName()}


def cmd_export(png):
    doc = _doc()
    doc.setBatchmode(True)
    doc.save()
    Path(png).parent.mkdir(parents=True, exist_ok=True)
    ok = doc.exportImage(png, InfoObject())
    doc.setBatchmode(False)
    return {"exported": ok, "png": png}


def cmd_state():
    docs = Krita.instance().documents()
    active = Krita.instance().activeDocument()
    return {
        "documents": [d.fileName() for d in docs],
        "active": active.fileName() if active else None,
        "modified": active.modified() if active else None,
    }


def cmd_windows():
    # FIXME: fake, spike debugging only.
    return {"windows": [[w.metaObject().className(), w.windowTitle(), w.isModal()]
                        for w in QApplication.topLevelWidgets() if w.isVisible()]}


COMMANDS = {
    "windows": cmd_windows, "screenshot": cmd_screenshot, "explore": cmd_explore,
    "new": cmd_new, "open": cmd_open, "layer": cmd_layer, "reference": cmd_reference,
    "save": cmd_save, "export": cmd_export, "state": cmd_state,
}


def _log(msg):
    # FIXME: fake, spike debugging.
    with open(ROOT.parent / "plugin.log", "a") as f:
        f.write(msg + "\n")


class Server:
    def __init__(self):
        QLocalServer.removeServer(SOCKET)
        self.server = QLocalServer()
        self.server.newConnection.connect(self._accept)
        self.server.listen(SOCKET)

    def _accept(self):
        conn = self.server.nextPendingConnection()
        conn.readyRead.connect(lambda: self._read(conn))

    def _read(self, conn):
        while conn.canReadLine():
            line = bytes(conn.readLine()).decode()
            _log("recv " + line.strip())
            try:
                req = json.loads(line)
                reply = {"ok": True, **COMMANDS[req.pop("cmd")](**req)}
            except Exception as e:  # report any failure to the CLI
                reply = {"ok": False, "error": f"{type(e).__name__}: {e}"}
            _log("reply " + json.dumps(reply))
            conn.write((json.dumps(reply) + "\n").encode())
            conn.flush()


class McTexturesExtension(Extension):
    def setup(self):
        self.server = Server()

    def createActions(self, window):
        pass


# ---------------------------------------------------------------- docker

class TextureList(QListWidget):
    def mimeData(self, items):
        data = QMimeData()
        data.setUrls([QUrl.fromLocalFile(i.data(Qt.ItemDataRole.UserRole)) for i in items])
        return data


class McTexturesDocker(DockWidget):
    def __init__(self):
        super().__init__()
        self.setWindowTitle("Minecraft textures")
        index = ROOT / "index.json"
        self.entries = json.loads(index.read_text()) if index.exists() else []
        self.icons = {}

        body = QWidget()
        layout = QVBoxLayout(body)
        self.query = QLineEdit()
        self.query.setPlaceholderText("horse, cheval, interface cheval...")
        self.list = TextureList()
        self.list.setViewMode(QListView.ViewMode.IconMode)
        self.list.setIconSize(QSize(48, 48))
        self.list.setGridSize(QSize(64, 64))
        self.list.setResizeMode(QListView.ResizeMode.Adjust)
        self.list.setDragEnabled(True)
        self.list.setDragDropMode(QListWidget.DragDropMode.DragOnly)
        self.count = QLabel()
        layout.addWidget(self.query)
        layout.addWidget(self.count)
        layout.addWidget(self.list)
        self.results, self.shown = [], 0
        # Next page when the scroll reaches the bottom of what is shown.
        bar = self.list.verticalScrollBar()
        bar.valueChanged.connect(lambda v: v >= bar.maximum() - 64 and self.more())
        self.setWidget(body)

        self.timer = QTimer(singleShot=True, interval=120)
        self.timer.timeout.connect(self.refresh)
        self.query.textChanged.connect(lambda _: self.timer.start())
        self.refresh()

    def icon(self, path):
        if path not in self.icons:
            pix = QPixmap(path)
            if not pix.isNull():
                pix = pix.scaled(48, 48, Qt.AspectRatioMode.KeepAspectRatio,
                                 Qt.TransformationMode.FastTransformation)
            self.icons[path] = QIcon(pix)
        return self.icons[path]

    PAGE = 120

    def refresh(self):
        self.list.clear()
        self.results = search(self.entries, self.query.text(), limit=len(self.entries))
        self.shown = 0
        self.more()
        QTimer.singleShot(0, self.fill)

    def fill(self):
        """A page that does not fill the panel shows no scroll bar, so nothing
        would ever ask for more: add pages, after layout, until one appears."""
        if self.shown < len(self.results) and not self.list.verticalScrollBar().maximum():
            self.more()
            QTimer.singleShot(0, self.fill)

    def more(self):
        page = self.results[self.shown:self.shown + self.PAGE]
        for e in page:
            path = str(ROOT / "textures" / e["path"])
            label = (e["fr"] or e["en"] or [Path(e["path"]).stem])[0]
            item = QListWidgetItem(self.icon(path), "")
            item.setToolTip(f"{label}\n{e['path']}")
            item.setData(Qt.ItemDataRole.UserRole, path)
            self.list.addItem(item)
        self.shown += len(page)
        self.count.setText(f"{len(self.results)} textures")

    def canvasChanged(self, canvas):
        pass


Krita.instance().addExtension(McTexturesExtension(Krita.instance()))
Krita.instance().addDockWidgetFactory(
    DockWidgetFactory("mc_textures_docker", DockWidgetFactoryBase.DockPosition.DockRight, McTexturesDocker))
