#include "showbar.h"

#include "player.h"

#include <KLocalizedString>

#include <QHBoxLayout>
#include <QLabel>
#include <QToolButton>

using namespace Qt::StringLiterals;

ShowBar::ShowBar(Player *player, QWidget *parent)
    : QWidget(parent)
    , m_player(player)
{
    auto *row = new QHBoxLayout(this);
    const auto button = [this, row](const QString &icon, const QString &text, const std::function<void()> &does) {
        auto *b = new QToolButton;
        b->setIcon(QIcon::fromTheme(icon));
        b->setIconSize({22, 22});
        b->setToolTip(text);
        b->setAccessibleName(text);
        b->setAutoRaise(true);
        connect(b, &QToolButton::clicked, this, does);
        row->addWidget(b);
        return b;
    };
    auto *icon = new QLabel;
    icon->setPixmap(QIcon::fromTheme(u"video-television"_s).pixmap(22, 22));
    row->addWidget(icon);
    m_title = new QLabel;
    m_title->setTextFormat(Qt::PlainText);
    row->addWidget(m_title, 1);
    button(u"media-skip-backward"_s, i18nc("@info:tooltip photo", "Previous"), [this] {
        send({{u"step"_s, -1}});
    });
    m_pause = button(u"media-playback-pause"_s, {}, [this] {
        send({{u"paused"_s, !m_player->show().value_or(Show{}).paused}});
    });
    button(u"media-skip-forward"_s, i18nc("@info:tooltip photo", "Next"), [this] {
        send({{u"step"_s, 1}});
    });
    m_shuffle = button(u"media-playlist-shuffle"_s, i18nc("@info:tooltip", "Random order"), [this] {
        send({{u"shuffle"_s, !m_player->show().value_or(Show{}).shuffle}});
    });
    m_shuffle->setCheckable(true);
    row->addSpacing(24);
    button(u"window-close"_s, i18nc("@info:tooltip", "Close the slideshow"), [this] {
        m_player->remove(u"/player/overlay"_s, this, [this](const Answer &a) {
            if (!a.ok()) {
                Q_EMIT failed(a.text());
            }
        });
    });
    connect(player, &Player::showChanged, this, &ShowBar::update);
    update();
}

void ShowBar::send(const QJsonObject &change)
{
    auto body = change;
    body[u"kind"] = u"photos"_s;
    m_player->put(u"/player/overlay"_s, body, this, [this](const Answer &a) {
        if (!a.ok()) {
            Q_EMIT failed(a.text());
        }
        update();
    });
}

void ShowBar::update()
{
    const auto &s = m_player->show();
    setVisible(s.has_value());
    if (!s) {
        return;
    }
    const auto title = s->title.isEmpty() ? i18nc("@info a slideshow of all photos", "All photos") : s->title;
    QStringList text{i18nc("@info slideshow: title, photo %2 of %3", "On the TV: %1, %2 of %3", title, s->index + 1, s->count)};
    if (s->photo && !s->photo->caption.isEmpty()) {
        text.append(s->photo->caption);
    }
    m_title->setText(text.join(u"  ·  "_s));
    const auto pause = s->paused ? i18nc("@info:tooltip slideshow", "Continue") : i18nc("@info:tooltip slideshow", "Pause");
    m_pause->setIcon(QIcon::fromTheme(s->paused ? u"media-playback-start"_s : u"media-playback-pause"_s));
    m_pause->setToolTip(pause);
    m_pause->setAccessibleName(pause);
    m_shuffle->setChecked(s->shuffle);
}
