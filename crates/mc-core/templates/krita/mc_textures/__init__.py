"""Minecraft textures for Krita, installed and updated by mc-cli.

Two faces:

- a local socket through which mc-cli drives Krita: one JSON command per
  line, one JSON reply per line;
- a docker listing the vanilla textures of mc-cli's index, searched in
  English and French; a texture dragged to the canvas opens Krita's own drop
  menu (new layer, reference image...).

mc-cli writes `settings.json` next to this file (the socket name, the index
directory) and `VERSION`, which tells it whether the running plugin is the
one it installed. Edits here are overwritten.
"""

import json
import os
import re
import sys
from pathlib import Path

import krita
from krita import DockWidget, DockWidgetFactory, DockWidgetFactoryBase, Extension, InfoObject, Krita

try:
    from PyQt6.QtCore import QEventLoop, QMimeData, QPoint, QSize, Qt, QTimer, QUrl
    from PyQt6.QtGui import QIcon, QImage, QPixmap
    from PyQt6.QtNetwork import QLocalServer
    from PyQt6.QtWidgets import (QLabel, QLineEdit, QListView, QListWidget, QListWidgetItem,
                                 QVBoxLayout, QWidget)
except ImportError:
    from PyQt5.QtCore import QEventLoop, QMimeData, QPoint, QSize, Qt, QTimer, QUrl
    from PyQt5.QtGui import QIcon, QImage, QPixmap
    from PyQt5.QtNetwork import QLocalServer
    from PyQt5.QtWidgets import (QLabel, QLineEdit, QListView, QListWidget, QListWidgetItem,
                                 QVBoxLayout, QWidget)

HERE = Path(__file__).parent
sys.path.insert(0, str(HERE))
from search import prepare, search  # noqa: E402

VERSION = (HERE / "VERSION").read_text().strip() if (HERE / "VERSION").exists() else "unknown"
PIXEL_PRESET = "u) Pixel Art"
# Krita's layer panel catches up with a document on a timer. Closing the
# document first crashes Krita on Windows (5.3 and 6.0): the timer then
# updates a model whose image is gone.
SETTLE_MS = 500
DOCKER_ID = "mc_textures_docker"


def settings():
    path = HERE / "settings.json"
    return json.loads(path.read_text()) if path.exists() else {}


# ---------------------------------------------------------------- commands

def _find(path):
    """The open document saved at `path`, or None."""
    target = os.path.realpath(path)
    for doc in Krita.instance().documents():
        if doc.fileName() and os.path.realpath(doc.fileName()) == target:
            return doc
    return None


def _pixel_grid(doc):
    grid = krita.GridConfig()
    grid.setSpacing(QPoint(1, 1))
    grid.setSubdivision(1)
    grid.setVisible(True)
    doc.setGridConfig(grid)


def _ready_to_draw(doc):
    """Pixel brush at 1 px, a grid on every pixel, zoomed to fit, docker shown."""
    app = Krita.instance()
    window = app.activeWindow()
    view = window.activeView()
    preset = app.resources("preset").get(PIXEL_PRESET)
    if preset:
        view.setCurrentBrushPreset(preset)
    view.setBrushSize(1.0)
    _pixel_grid(doc)
    app.action("zoom_to_fit").trigger()
    for dock in window.dockers():
        if dock.objectName() == DOCKER_ID:
            dock.show()
            dock.raise_()


def _shown():
    """The view the person looks at, if it holds a document."""
    view = Krita.instance().activeWindow().activeView()
    return view if view and view.document() else None


def _show_new(doc, background):
    """Shows `doc`, which has no view yet, ready to draw. In the background,
    the document the person looks at stays shown, with their brush."""
    window = Krita.instance().activeWindow()
    shown = _shown() if background else None
    window.addView(doc)
    if shown is None:
        _ready_to_draw(doc)
    else:
        _pixel_grid(doc)
        window.showView(shown)


def _image_bytes(image):
    image = image.convertToFormat(QImage.Format.Format_ARGB32)
    ptr = image.constBits()
    ptr.setsize(image.sizeInBytes())
    return image, bytes(ptr)


def _save(doc, path=None):
    doc.setBatchmode(True)
    try:
        ok = doc.saveAs(path) if path else doc.save()
    finally:
        doc.setBatchmode(False)
    if not ok:
        raise RuntimeError(f"Krita could not save {path or doc.fileName()}")


def cmd_version():
    return {"version": VERSION}


def cmd_state():
    active = Krita.instance().activeDocument()
    return {
        "documents": [d.fileName() for d in Krita.instance().documents() if d.fileName()],
        "active": active.fileName() if active and active.fileName() else None,
    }


def cmd_new(path, width, height, layers, background=False):
    """A new document at `path`: `layers` (PNG files, bottom first) under an
    empty `texture` layer, the active one, shown, then saved."""
    app = Krita.instance()
    doc = app.createDocument(width, height, Path(path).stem, "RGBA", "U8", "", 72.0)
    # The default layer is opaque white: clear and reuse it rather than
    # remove it, as a removed layer races with Krita's thumbnail thread.
    bottom = doc.topLevelNodes()[0]
    bottom.setPixelData(bytes(width * height * 4), 0, 0, width, height)
    bottom.setName("texture")
    texture = bottom
    for i, png in enumerate(layers):
        image, data = _image_bytes(QImage(png))
        node = bottom if i == 0 else doc.createNode(Path(png).stem, "paintlayer")
        node.setName(Path(png).stem)
        node.setPixelData(data, 0, 0, image.width(), image.height())
        if i > 0:
            doc.rootNode().addChildNode(node, None)
    if layers:
        texture = doc.createNode("texture", "paintlayer")
        doc.rootNode().addChildNode(texture, None)
    doc.setActiveNode(texture)
    _show_new(doc, background)
    # Saving before the view and Krita's jobs are done crashes Krita's
    # thumbnail thread.
    doc.waitForDone()
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    _save(doc, path)
    return {"document": path}


def cmd_open(path, background=False):
    doc = _find(path)
    app = Krita.instance()
    if doc is None:
        doc = app.openDocument(path)
        if doc is None:
            raise RuntimeError(f"Krita could not open {path}")
        _show_new(doc, background)
        return {"document": path}
    for view in app.activeWindow().views():
        if view.document() and view.document().fileName() == doc.fileName():
            app.activeWindow().showView(view)
            break
    _ready_to_draw(doc)
    return {"document": path}


def _settle():
    """Runs Krita's pending updates for SETTLE_MS."""
    loop = QEventLoop()
    QTimer.singleShot(SETTLE_MS, loop.quit)
    loop.exec()


def cmd_close(path):
    doc = _find(path)
    if doc is not None:
        doc.waitForDone()
        _settle()
        doc.setBatchmode(True)
        doc.close()
    return {"closed": path}


def cmd_export(path, png):
    """Saves the open document at `path`, then writes its image to `png`."""
    doc = _find(path)
    if doc is None:
        raise RuntimeError(f"{path} is not open in Krita")
    doc.waitForDone()
    _save(doc)
    Path(png).parent.mkdir(parents=True, exist_ok=True)
    doc.setBatchmode(True)
    try:
        ok = doc.exportImage(png, InfoObject())
    finally:
        doc.setBatchmode(False)
    if not ok:
        raise RuntimeError(f"Krita could not export {png}")
    return {"png": png}


# The draft to make active in a document that is not shown, by file name:
# Krita sets the active layer of the document it shows only. Kept by its
# name, as the document may be closed, then opened again, in the meantime.
PENDING = {}


def _activate(doc, layer):
    if Krita.instance().activeDocument() == doc:
        doc.setActiveNode(layer)
    else:
        PENDING[doc.fileName()] = layer.name()


def _activate_pending():
    doc = Krita.instance().activeDocument()
    name = PENDING.pop(doc.fileName(), None) if doc else None
    if name is None:
        return
    for _, layer in _drafts(doc.topLevelNodes()):
        if layer.name() == name:
            doc.setActiveNode(layer)


def _drafts(nodes):
    """The layers `cmd_draft` made, `draft <n>`, groups included. A draft the
    person renamed is theirs."""
    for node in nodes:
        match = re.fullmatch(r"draft (\d+)", node.name())
        if match:
            yield int(match.group(1)), node
        yield from _drafts(node.childNodes())


def cmd_draft(path, png):
    """Puts the image `png` on a new layer above the others, the active one,
    and hides the previous drafts. The document is left unsaved."""
    doc = _find(path)
    if doc is None:
        raise RuntimeError(f"{path} is not open in Krita")
    if (doc.colorModel(), doc.colorDepth()) != ("RGBA", "U8"):
        raise RuntimeError("the document is no longer in 8-bit RGB: convert it back "
                           "with Image > Convert Image Color Space")
    doc.waitForDone()
    image, data = _image_bytes(QImage(png))
    drafts = list(_drafts(doc.topLevelNodes()))
    name = f"draft {max((n for n, _ in drafts), default=0) + 1}"
    layer = doc.createNode(name, "paintlayer")
    layer.setPixelData(data, 0, 0, image.width(), image.height())
    doc.rootNode().addChildNode(layer, None)
    for _, node in drafts:
        node.setVisible(False)
    _activate(doc, layer)
    doc.refreshProjection()
    doc.waitForDone()
    doc.setModified(True)
    return {"layer": name}


def cmd_image(path, png):
    """Writes the visible image of the open document at `path` to `png`,
    without saving the document."""
    doc = _find(path)
    if doc is None:
        raise RuntimeError(f"{path} is not open in Krita")
    doc.waitForDone()
    if not doc.projection(0, 0, doc.width(), doc.height()).save(png, "PNG"):
        raise RuntimeError(f"Krita could not write {png}")
    return {"png": png}


def cmd_reload():
    """Reloads the docker's index, after mc-cli changed `settings.json`."""
    for docker in DOCKERS:
        docker.load()
    return {}


COMMANDS = {
    "version": cmd_version, "state": cmd_state, "new": cmd_new, "open": cmd_open,
    "close": cmd_close, "export": cmd_export, "draft": cmd_draft, "image": cmd_image,
    "reload": cmd_reload,
}


class Server:
    def __init__(self, name):
        QLocalServer.removeServer(name)
        self.server = QLocalServer()
        self.server.newConnection.connect(self._accept)
        self.server.listen(name)
        self.connections = []

    def _accept(self):
        conn = self.server.nextPendingConnection()
        self.connections.append(conn)
        conn.readyRead.connect(lambda: self._read(conn))
        conn.disconnected.connect(lambda: self._drop(conn))

    def _drop(self, conn):
        if conn in self.connections:
            self.connections.remove(conn)
        conn.deleteLater()

    def _read(self, conn):
        while conn.canReadLine():
            line = bytes(conn.readLine()).decode()
            try:
                request = json.loads(line)
                reply = {"ok": True, **COMMANDS[request.pop("cmd")](**request)}
            except Exception as e:  # every failure goes back to mc-cli
                reply = {"ok": False, "error": f"{type(e).__name__}: {e}"}
            conn.write((json.dumps(reply) + "\n").encode())
            conn.flush()


class McTexturesExtension(Extension):
    def setup(self):
        name = settings().get("socket")
        self.server = Server(name) if name else None

    def createActions(self, window):
        pass


# ---------------------------------------------------------------- docker

DOCKERS = []


class TextureList(QListWidget):
    def mimeData(self, items):
        # A file URL only: Krita's canvas then offers its drop menu without
        # asking which of two sources to use.
        data = QMimeData()
        data.setUrls([QUrl.fromLocalFile(i.data(Qt.ItemDataRole.UserRole)) for i in items])
        return data


class McTexturesDocker(DockWidget):
    PAGE = 120

    def __init__(self):
        super().__init__()
        self.setWindowTitle("Minecraft textures")
        self.entries, self.results, self.shown, self.icons = [], [], 0, {}
        self.root = None

        body = QWidget()
        layout = QVBoxLayout(body)
        self.query = QLineEdit()
        self.query.setPlaceholderText("horse, cheval, interface cheval, bois bloc...")
        self.count = QLabel()
        self.list = TextureList()
        self.list.setViewMode(QListView.ViewMode.IconMode)
        self.list.setIconSize(QSize(48, 48))
        self.list.setGridSize(QSize(64, 64))
        self.list.setResizeMode(QListView.ResizeMode.Adjust)
        self.list.setDragEnabled(True)
        self.list.setDragDropMode(QListWidget.DragDropMode.DragOnly)
        layout.addWidget(self.query)
        layout.addWidget(self.count)
        layout.addWidget(self.list)
        self.setWidget(body)

        self.timer = QTimer(singleShot=True, interval=120)
        self.timer.timeout.connect(self.refresh)
        self.query.textChanged.connect(lambda _: self.timer.start())
        bar = self.list.verticalScrollBar()
        bar.valueChanged.connect(lambda v: v >= bar.maximum() - 64 and self.more())
        DOCKERS.append(self)
        self.load()

    def load(self):
        index = settings().get("index")
        root = Path(index) if index else None
        if root != self.root:
            self.root, self.icons = root, {}
            path = root / "index.json" if root else None
            self.entries = prepare(json.loads(path.read_text())) if path and path.exists() else []
            self.refresh()

    def icon(self, path):
        if path not in self.icons:
            pix = QPixmap(path)
            if not pix.isNull():
                pix = pix.scaled(48, 48, Qt.AspectRatioMode.KeepAspectRatio,
                                 Qt.TransformationMode.FastTransformation)
            self.icons[path] = QIcon(pix)
        return self.icons[path]

    def refresh(self):
        self.list.clear()
        self.results, self.shown = search(self.entries, self.query.text()), 0
        if not self.entries:
            self.count.setText("No index yet: run `mod texture open` once")
            return
        self.more()
        QTimer.singleShot(0, self.fill)

    def fill(self):
        """A page that does not fill the panel shows no scroll bar, so nothing
        would ask for more: add pages, after layout, until one appears."""
        if self.shown < len(self.results) and not self.list.verticalScrollBar().maximum():
            self.more()
            QTimer.singleShot(0, self.fill)

    def more(self):
        page = self.results[self.shown:self.shown + self.PAGE]
        for e in page:
            path = str(self.root / "textures" / e["path"])
            label = (e["fr"] or e["en"] or [Path(e["path"]).stem])[0]
            item = QListWidgetItem(self.icon(path), "")
            item.setToolTip(f"{label}\n{e['path']}")
            item.setData(Qt.ItemDataRole.UserRole, path)
            self.list.addItem(item)
        self.shown += len(page)
        self.count.setText(f"{len(self.results)} textures")

    def canvasChanged(self, canvas):
        # Once Krita is done showing the document.
        QTimer.singleShot(0, _activate_pending)


Krita.instance().addExtension(McTexturesExtension(Krita.instance()))
Krita.instance().addDockWidgetFactory(
    DockWidgetFactory(DOCKER_ID, DockWidgetFactoryBase.DockPosition.DockRight, McTexturesDocker))
