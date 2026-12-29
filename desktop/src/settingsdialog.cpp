#include "settingsdialog.h"

#include "own.h"
#include "settings.h"

#include <KLocalizedString>
#include <KMessageBox>

#include <QCheckBox>
#include <QComboBox>
#include <QDate>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QSpinBox>
#include <QVBoxLayout>

using namespace Qt::StringLiterals;

SettingsDialog::SettingsDialog(Player *player, Own *own, QWidget *parent)
    : QDialog(parent)
    , m_player(player)
    , m_own(own)
{
    setWindowTitle(i18nc("@title:window", "Settings"));
    setAttribute(Qt::WA_DeleteOnClose);
    auto *all = new QVBoxLayout(this);
    auto *form = new QFormLayout;
    all->addLayout(form);
    const auto heading = [form](const QString &text) {
        auto *l = new QLabel(u"<b>"_s + text.toHtmlEscaped() + u"</b>"_s);
        l->setContentsMargins(0, form->rowCount() > 0 ? 12 : 0, 0, 0);
        form->addRow(l);
    };

    const bool mine = own->isSetUp();
    heading(i18nc("@title:group", "Your library on this computer"));
    const auto plain = [](const QString &text) {
        auto *l = new QLabel(text);
        l->setTextFormat(Qt::PlainText);
        l->setWordWrap(true);
        return l;
    };
    auto *copying = new QCheckBox(i18nc("@option:check", "Copy it to the player"));
    if (mine) {
        form->addRow(i18nc("@label", "Folder:"), plain(own->path()));
        form->addRow(i18nc("@label", "Your name:"), plain(own->name()));
        form->addRow(i18nc("@label", "Only on this computer:"), plain(own->hereOnly().isEmpty() ? i18nc("@info folders", "none") : own->hereOnly().join(u", "_s)));
        auto *hint = plain(i18nc("@info", "To change that: right click on a folder, “Only on This Computer”."));
        hint->setForegroundRole(QPalette::PlaceholderText);
        form->addRow({}, hint);
        copying->setChecked(own->copying());
        copying->setToolTip(i18nc("@info:tooltip", "Without the copy, the TV and the app cannot show your photos. Switched off, the copy on the player is deleted; there, its files are kept in the trash for 30 days."));
        form->addRow({}, copying);
    } else {
        form->addRow(plain(i18nc("@info", "Not set up yet. With a library of your own, you have your photos on this computer, and the player gets a copy.")));
    }
    auto *setUp = new QPushButton(QIcon::fromTheme(u"folder-pictures"_s), mine ? i18nc("@action:button", "Change…") : i18nc("@action:button", "Set Up…"));
    auto *line = new QHBoxLayout;
    line->addWidget(setUp);
    line->addStretch();
    form->addRow({}, line);
    connect(setUp, &QPushButton::clicked, this, [this] {
        Q_EMIT setUpWanted();
        reject();
    });

    // Devices that send photos to the player, and whose photos they are.
    QList<std::pair<QCheckBox *, QString>> phones;
    if (mine) {
        const auto senders = player->state() == Player::Ready ? player->senders() : QList<Sender>();
        auto *who = new QVBoxLayout;
        for (const auto &s : senders) {
            const bool others = !s.library.isEmpty() && s.library != own->name();
            auto *c = new QCheckBox(QString(others ? i18nc("@option:check a device, and the library its photos come into now", "%1 (now to %2)", s.name, s.library) : s.name).replace(u'&', "&&"_L1));
            c->setChecked(s.library == own->name());
            c->setEnabled(own->isOnPlayer());
            who->addWidget(c);
            phones.append({c, s.name});
        }
        auto *hint = plain(player->state() != Player::Ready ? i18nc("@info", "This can be set when the player can be reached.")
                               : senders.isEmpty()          ? i18nc("@info", "No device has sent photos to the player yet. The prmp app does so, with “Upload from this device”.")
                               : !own->isOnPlayer()         ? i18nc("@info", "This needs the copy of your library on the player.")
                                                            : i18nc("@info", "What the devices ticked send to the player comes into your library. In the app on them you can also change your albums."));
        hint->setForegroundRole(QPalette::PlaceholderText);
        who->addWidget(hint);
        form->addRow(i18nc("@label phones and tablets", "Your devices:"), who);
    }

    // Those of the own library are those of the player, too, wherever this
    // computer is.
    QList<Player *> both;
    for (auto *p : {own->photos(), player}) {
        if (p->state() == Player::Ready && p->has(u"photos"_s)) {
            both.append(p);
        }
    }
    const auto &now = both.isEmpty() ? player->settings() : both.first()->settings();
    heading(i18nc("@title:group", "Slideshow (on every device)"));
    auto *seconds = new QSpinBox;
    seconds->setRange(3, 600);
    seconds->setValue(now.seconds);
    const auto suffix = [seconds](int n) {
        seconds->setSuffix(i18ncp("@item:valuesuffix", " second", " seconds", n));
    };
    suffix(now.seconds);
    connect(seconds, &QSpinBox::valueChanged, seconds, suffix);
    form->addRow(i18nc("@label:spinbox", "Time per photo:"), seconds);
    auto *order = new QComboBox;
    order->addItem(i18nc("@item:inlistbox sort by", "Date taken"), u"taken"_s);
    order->addItem(i18nc("@item:inlistbox sort by", "Name"), u"name"_s);
    order->addItem(i18nc("@item:inlistbox sort by", "Date of the file"), u"modified"_s);
    order->setCurrentIndex(std::max(order->findData(now.order), 0));
    form->addRow(i18nc("@label:listbox", "Order of a folder’s photos:"), order);
    auto *fade = new QCheckBox(i18nc("@option:check", "Fade from one photo into the next"));
    fade->setChecked(now.fade);
    form->addRow({}, fade);
    auto *captions = new QCheckBox(i18nc("@option:check", "Show captions"));
    captions->setChecked(now.captions);
    form->addRow({}, captions);
    auto *shuffle = new QCheckBox(i18nc("@option:check", "Random order"));
    shuffle->setChecked(now.shuffle);
    form->addRow({}, shuffle);
    const bool ready = !both.isEmpty();
    for (QWidget *w : {static_cast<QWidget *>(seconds), static_cast<QWidget *>(order), static_cast<QWidget *>(fade), static_cast<QWidget *>(captions), static_cast<QWidget *>(shuffle)}) {
        w->setEnabled(ready);
    }

    if (!mine) {
        heading(i18nc("@title:group", "Photos copied from this computer"));
    }
    auto *folder = new QLineEdit(this);
    folder->hide();
    folder->setPlaceholderText(Settings::userName());
    if (const auto name = Settings::copyFolder(); name != Settings::userName()) {
        folder->setText(name);
    }
    auto *monthly = new QCheckBox(i18nc("@option:check", "With a folder for each month"), this);
    monthly->setChecked(Settings::copyMonthly());
    monthly->hide();
    auto *example = new QLabel(this);
    example->hide();
    example->setTextFormat(Qt::PlainText);
    example->setForegroundRole(QPalette::PlaceholderText);
    const auto show = [=, this] {
        QStringList path{m_player->uploads(), folder->text().trimmed().isEmpty() ? Settings::userName() : folder->text().trimmed()};
        if (monthly->isChecked()) {
            path.append(QDate::currentDate().toString(u"yyyy-MM"_s));
        }
        path.removeAll({});
        example->setText(i18nc("@info %1: the path of a folder", "For example: %1", path.join(u'/')));
    };
    show();
    connect(folder, &QLineEdit::textChanged, example, show);
    connect(monthly, &QCheckBox::toggled, example, show);
    if (!mine) {
        for (auto *w : std::initializer_list<QWidget *>{folder, monthly, example}) {
            w->show();
        }
        form->addRow(i18nc("@label:textbox", "Folder in the library:"), folder);
        form->addRow({}, monthly);
        form->addRow({}, example);
    }

    heading(i18nc("@title:group", "Player"));
    const auto pairing = Settings::pairing();
    auto *who = new QLabel(pairing.valid() ? (player->name().isEmpty() ? pairing.host : i18nc("@info player and its address", "%1 (%2)", player->name(), pairing.host)) : i18nc("@info", "Not paired"));
    who->setTextFormat(Qt::PlainText);
    form->addRow(i18nc("@label", "Paired with:"), who);
    auto *pair = new QPushButton(QIcon::fromTheme(u"network-connect"_s), pairing.valid() ? i18nc("@action:button", "Pair with Another…") : i18nc("@action:button", "Pair…"));
    auto *unpair = new QPushButton(QIcon::fromTheme(u"network-disconnect"_s), i18nc("@action:button", "Unpair…"));
    unpair->setVisible(pairing.valid());
    auto *row = new QHBoxLayout;
    row->addWidget(pair);
    row->addWidget(unpair);
    row->addStretch();
    form->addRow({}, row);

    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
    all->addStretch();
    all->addWidget(buttons);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    connect(buttons, &QDialogButtonBox::accepted, this, [=, this] {
        Settings::setCopyFolder(folder->text());
        Settings::setCopyMonthly(monthly->isChecked());
        const auto trouble = [this](const Answer &a) {
            if (!a.ok()) {
                Q_EMIT failed(a.text());
            }
        };
        if (mine && copying->isChecked() != m_own->copying()) {
            m_own->set({{u"copying"_s, copying->isChecked()}}, m_own, [own = m_own](const Answer &a) {
                if (!a.ok()) {
                    Q_EMIT own->failed(a.text());
                }
            });
        }
        for (const auto &[box, name] : phones) {
            const auto &all = m_player->senders();
            const auto it = std::ranges::find(all, name, &Sender::name);
            const bool was = it != all.end() && it->library == m_own->name();
            if (box->isChecked() != was) {
                m_own->setSender(name, box->isChecked(), m_own, [own = m_own](const Answer &a) {
                    if (!a.ok()) {
                        Q_EMIT own->failed(a.text());
                    }
                });
            }
        }
        for (auto *p : both) {
            const auto &was = p->settings();
            QJsonObject change;
            const auto put = [&change](const QString &key, const auto &value, const auto &before) {
                if (value != before) {
                    change[key] = value;
                }
            };
            put(u"seconds"_s, seconds->value(), was.seconds);
            put(u"fade"_s, fade->isChecked(), was.fade);
            put(u"captions"_s, captions->isChecked(), was.captions);
            put(u"shuffle"_s, shuffle->isChecked(), was.shuffle);
            put(u"order"_s, order->currentData().toString(), was.order);
            if (!change.isEmpty()) {
                p->put(u"/photos"_s, change, parentWidget(), trouble);
            }
        }
        accept();
    });
    connect(pair, &QPushButton::clicked, this, [this] {
        Q_EMIT pairWanted();
        accept();
    });
    connect(unpair, &QPushButton::clicked, this, [this, mine] {
        const auto answer = KMessageBox::warningContinueCancel(this,
                                                               mine ? i18nc("@info", "Your photos stay on this computer, and the copy on the player stays as it is now. To go on with it, you need a new code from the player.")
                                                                    : i18nc("@info", "To use the program again, you need a new code from the player."),
                                                               i18nc("@title:window", "Unpair this computer?"),
                                                               KGuiItem(i18nc("@action:button", "Unpair"), u"network-disconnect"_s),
                                                               KStandardGuiItem::cancel(),
                                                               {},
                                                               KMessageBox::Notify | KMessageBox::Dangerous);
        if (answer != KMessageBox::Continue) {
            return;
        }
        // The player forgets this computer, if it can be reached.
        const auto forget = [player = m_player, own = m_own](const Answer &) {
            Settings::setPairing({});
            player->start({});
            own->handOver();
        };
        m_player->get(u"/devices/me"_s, {}, m_player, [player = m_player, forget](const Answer &a) {
            if (a.ok()) {
                player->remove(u"/devices/"_s + QString::number(a.json[u"id"].toInteger()), player, forget);
            } else {
                forget(a);
            }
        });
        accept();
    });
}
