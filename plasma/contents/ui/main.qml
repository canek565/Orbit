pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.components as PC
import org.kde.plasma.plasma5support as Support
import org.kde.kirigami as Kirigami

PlasmoidItem {
    id: root
    readonly property bool ru: Qt.locale().name.startsWith("ru")
    property var snapshot: ({})
    readonly property int count: Number(snapshot.count ?? -1)
    readonly property string heading: count < 0 ? (ru ? "Откройте Orbit для проверки" : "Open Orbit to check")
        : snapshot.partial && count === 0 ? (ru ? "Проверка не завершена" : "Incomplete check")
        : count === 0 ? (ru ? "Обновления отсутствуют" : "Up to date")
        : (ru ? "Доступно обновлений · " : "Updates · ") + count + (snapshot.partial ? "+" : "")
    readonly property string stamp: snapshot.time ? new Date(snapshot.time * 1000).toLocaleString(Qt.locale(), Locale.ShortFormat) : ""
    readonly property string readStatus: 'cat "${XDG_CACHE_HOME:-$HOME/.cache}/orbit-store/widget.json"'
    readonly property string launch: 'if [ -x "$HOME/.local/bin/orbit-store" ]; then "$HOME/.local/bin/orbit-store" --updates >/dev/null 2>&1 & else /usr/bin/orbit-store --updates >/dev/null 2>&1 & fi'
    toolTipMainText: "Orbit Store"
    toolTipSubText: heading + "\n" + stamp
    preferredRepresentation: compactRepresentation
    Support.DataSource {
        id: source
        engine: "executable"
        interval: 60000
        connectedSources: [root.readStatus]
        onNewData: function(key, data) {
            if (key !== root.readStatus) return
            try { root.snapshot = JSON.parse(data.stdout) } catch (err) { root.snapshot = {} }
        }
    }
    Support.DataSource {
        id: opener
        engine: "executable"
        onNewData: function(key, data) { disconnectSource(key) }
    }
    compactRepresentation: MouseArea {
        Layout.minimumWidth: Kirigami.Units.iconSizes.smallMedium
        Layout.minimumHeight: Kirigami.Units.iconSizes.smallMedium
        onClicked: root.expanded = !root.expanded
        Image {
            anchors.fill: parent
            fillMode: Image.PreserveAspectFit
            source: "orbit.svg"
        }
        Rectangle {
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            visible: root.count > 0 || !!root.snapshot.partial
            height: Math.min(22, Math.max(14, parent.height * 0.44))
            width: Math.max(height, number.implicitWidth + 6)
            radius: height / 2
            color: "#65e5d1"
            Text {
                id: number
                anchors.centerIn: parent
                color: "#112239"
                font.bold: true
                font.pixelSize: parent.height * 0.72
                text: root.count > 99 ? "99+" : root.count > 0 ? root.count : "!"
            }
        }
    }
    fullRepresentation: ColumnLayout {
        Layout.preferredWidth: Kirigami.Units.gridUnit * 18
        Layout.preferredHeight: implicitHeight
        spacing: Kirigami.Units.smallSpacing
        Kirigami.Heading { text: "Orbit Store"; level: 3 }
        PC.Label { text: root.heading; font.bold: true }
        PC.Label { text: root.stamp; opacity: 0.75; visible: text.length > 0 }
        Repeater {
            model: root.snapshot.items || []
            PC.Label {
                required property string modelData
                Layout.fillWidth: true
                text: modelData
                textFormat: Text.PlainText
                elide: Text.ElideRight
            }
        }
        PC.Button {
            Layout.fillWidth: true
            text: root.ru ? "Открыть обновления" : "Open updates"
            icon.name: "view-refresh"
            onClicked: { opener.connectSource(root.launch); root.expanded = false }
        }
    }
}
