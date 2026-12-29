#include "copystatus.h"

#include "own.h"

#include <KLocalizedString>

#include <QDialog>
#include <QDialogButtonBox>
#include <QLabel>
#include <QLocale>
#include <QPushButton>
#include <QVBoxLayout>

using namespace Qt::StringLiterals;

namespace
{
/// How far it is, in few words.
QString shortText(const CopyState &c)
{
    switch (c.state) {
    case CopyState::Off:
        return i18nc("@info:status", "Not copied to the player");
    case CopyState::Away:
        if (c.files > 0) {
            return i18ncp("@info:status", "Player away, %1 file waits", "Player away, %1 files wait", c.files);
        }
        return i18nc("@info:status", "Player away");
    case CopyState::Comparing:
        return i18nc("@info:status", "Comparing with the player…");
    case CopyState::Copying:
        return i18ncp("@info:status", "Copying to the player: %1 file left", "Copying to the player: %1 files left", c.files);
    case CopyState::Fetching:
        return i18ncp("@info:status", "Bringing back from the player: %1 file left", "Bringing back from the player: %1 files left", c.files);
    case CopyState::Receiving:
        return i18ncp("@info:status", "Photos from phones: %1 is still coming", "Photos from phones: %1 are still coming", c.files);
    case CopyState::Waiting:
        return i18nc("@info:status", "The copy has a question");
    case CopyState::Failed:
        return i18nc("@info:status", "Not copied to the player");
    case CopyState::Done:
        return c.problems.isEmpty() ? i18nc("@info:status", "Copied to the player") : i18nc("@info:status", "Copied to the player, but for some files");
    }
    return {};
}

QString iconOf(const CopyState &c)
{
    switch (c.state) {
    case CopyState::Off:
        return u"network-disconnect"_s;
    case CopyState::Away:
        return u"network-offline"_s;
    case CopyState::Comparing:
    case CopyState::Copying:
    case CopyState::Fetching:
    case CopyState::Receiving:
        return u"view-refresh"_s;
    case CopyState::Waiting:
        return u"dialog-question"_s;
    case CopyState::Failed:
        return u"dialog-warning"_s;
    case CopyState::Done:
        return c.problems.isEmpty() ? u"dialog-ok-apply"_s : u"dialog-warning"_s;
    }
    return {};
}
}

CopyStatus::CopyStatus(Own *own, Player *player, QWidget *parent)
    : QToolButton(parent)
    , m_own(own)
    , m_player(player)
{
    setAutoRaise(true);
    setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
    setToolTip(i18nc("@info:tooltip", "Your library’s copy on the player: click for more"));
    connect(own, &Own::changed, this, &CopyStatus::update);
    connect(own, &Own::copyChanged, this, &CopyStatus::update);
    connect(player, &Player::stateChanged, this, &CopyStatus::update);
    connect(this, &QToolButton::clicked, this, &CopyStatus::open);
    update();
}

void CopyStatus::update()
{
    setVisible(m_own->isSetUp());
    const auto &c = m_own->copy();
    const bool paired = m_player->pairing().valid();
    setText(paired ? shortText(c) : i18nc("@info:status", "Not paired with a player"));
    setIcon(QIcon::fromTheme(paired ? iconOf(c) : u"network-disconnect"_s));
}

QString CopyStatus::about() const
{
    const auto &c = m_own->copy();
    QStringList text;
    if (!m_player->pairing().valid()) {
        text.append(i18nc("@info", "This computer is not paired with a player. Your photos are only here, and can only be shown here."));
    } else {
        switch (c.state) {
        case CopyState::Off:
            text.append(m_own->copying() ? i18nc("@info", "Your library is not copied yet.") : i18nc("@info", "Your library is not copied to the player: that is switched off in the settings. The TV and the app cannot show it."));
            break;
        case CopyState::Away:
            text.append(i18nc("@info", "The player does not answer: this computer is not at home, or the player is switched off. You can go on as always. As soon as the player answers, everything new is copied by itself."));
            if (c.files > 0) {
                text.append(i18np("%1 file waits for that.", "%1 files wait for that.", c.files));
            }
            break;
        case CopyState::Comparing:
            text.append(i18nc("@info", "The library is being compared with its copy on the player."));
            break;
        case CopyState::Copying:
            text.append(i18np("%1 file (%2) is still to be copied to the player. This goes on by itself, also when you close this program.",
                              "%1 files (%2) are still to be copied to the player. This goes on by itself, also when you close this program.",
                              c.files,
                              QLocale().formattedDataSize(c.bytes)));
            break;
        case CopyState::Fetching:
            text.append(i18np("%1 file is still to come from the player into your library.", "%1 files are still to come from the player into your library.", c.files));
            break;
        case CopyState::Receiving:
            text.append(i18np("%1 photo from a phone is still to come from the player into your library. Then you find it at the left under “New”.",
                              "%1 photos from phones are still to come from the player into your library. Then you find them at the left under “New”.",
                              c.files));
            break;
        case CopyState::Waiting:
            text.append(i18nc("@info", "Something has to be decided first: see the question at the top of the window."));
            break;
        case CopyState::Failed:
            text.append(i18nc("@info", "The library could not be copied to the player. The program tries again by itself."));
            break;
        case CopyState::Done:
            text.append(i18nc("@info", "Everything in your library is on the player, too. The TV and the app can show it, also while this computer is switched off."));
            break;
        }
        if (!c.error.isEmpty()) {
            text.append(c.error);
        }
        if (c.last.isValid()) {
            text.append(i18nc("@info %1: date and time", "The copy was last complete on %1.", QLocale().toString(c.last, QLocale::ShortFormat)));
        }
    }
    if (!m_own->hereOnly().isEmpty()) {
        text.append(i18nc("@info %1: names of folders", "Only on this computer: %1", m_own->hereOnly().join(u", "_s)));
    }
    if (!c.problems.isEmpty()) {
        QStringList lines{i18np("%1 file was not copied:", "%1 files were not copied:", c.problems.size())};
        for (const auto &[file, why] : c.problems.first(std::min<qsizetype>(c.problems.size(), 12))) {
            lines.append(u"  "_s + file + u": "_s + why);
        }
        if (c.problems.size() > 12) {
            lines.append(u"  …"_s);
        }
        text.append(lines.join(u'\n'));
    }
    return text.join(u"\n\n"_s);
}

void CopyStatus::open()
{
    auto *d = new QDialog(window());
    d->setAttribute(Qt::WA_DeleteOnClose);
    d->setWindowTitle(i18nc("@title:window", "The copy on the player"));
    auto *all = new QVBoxLayout(d);
    auto *text = new QLabel;
    text->setTextFormat(Qt::PlainText);
    text->setWordWrap(true);
    text->setMinimumWidth(460);
    text->setTextInteractionFlags(Qt::TextSelectableByMouse);
    all->addWidget(text);
    all->addStretch();
    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Close);
    auto *how = buttons->addButton(i18nc("@action:button", "How It Works"), QDialogButtonBox::HelpRole);
    how->setIcon(QIcon::fromTheme(u"help-about"_s));
    auto *now = buttons->addButton(i18nc("@action:button", "Compare Now"), QDialogButtonBox::ActionRole);
    now->setIcon(QIcon::fromTheme(u"view-refresh"_s));
    auto *pair = buttons->addButton(i18nc("@action:button", "Pair…"), QDialogButtonBox::ActionRole);
    pair->setIcon(QIcon::fromTheme(u"network-connect"_s));
    all->addWidget(buttons);
    const auto show = [this, text, now, pair] {
        text->setText(about());
        const bool paired = m_player->pairing().valid();
        const auto s = m_own->copy().state;
        now->setVisible(paired);
        now->setEnabled(s == CopyState::Away || s == CopyState::Failed || s == CopyState::Done);
        pair->setVisible(!paired);
    };
    show();
    connect(m_own, &Own::copyChanged, d, show);
    connect(m_own, &Own::changed, d, show);
    connect(now, &QPushButton::clicked, m_own, [this] {
        m_own->order(u"now"_s);
    });
    connect(pair, &QPushButton::clicked, this, [this, d] {
        d->accept();
        Q_EMIT pairWanted();
    });
    connect(how, &QPushButton::clicked, this, [this, d] {
        d->accept();
        Q_EMIT explanationWanted();
    });
    connect(buttons, &QDialogButtonBox::rejected, d, &QDialog::reject);
    d->open();
}
