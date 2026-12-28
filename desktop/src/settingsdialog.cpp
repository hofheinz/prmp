#include "settingsdialog.h"

#include "player.h"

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

SettingsDialog::SettingsDialog(Player *player, QWidget *parent)
    : QDialog(parent)
    , m_player(player)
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

    const auto &now = player->settings();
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
    const bool ready = player->state() == Player::Ready && player->has(u"photos"_s);
    for (QWidget *w : {static_cast<QWidget *>(seconds), static_cast<QWidget *>(order), static_cast<QWidget *>(fade), static_cast<QWidget *>(captions), static_cast<QWidget *>(shuffle)}) {
        w->setEnabled(ready);
    }

    heading(i18nc("@title:group", "Photos copied from this computer"));
    auto *folder = new QLineEdit;
    folder->setPlaceholderText(Settings::userName());
    if (const auto name = Settings::copyFolder(); name != Settings::userName()) {
        folder->setText(name);
    }
    form->addRow(i18nc("@label:textbox", "Folder in the library:"), folder);
    auto *monthly = new QCheckBox(i18nc("@option:check", "With a folder for each month"));
    monthly->setChecked(Settings::copyMonthly());
    form->addRow({}, monthly);
    auto *example = new QLabel;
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
    form->addRow({}, example);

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
        const auto &was = m_player->settings();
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
        if (change.isEmpty() || !ready) {
            accept();
            return;
        }
        m_player->put(u"/photos"_s, change, this, [this](const Answer &a) {
            if (!a.ok()) {
                Q_EMIT failed(a.text());
            }
            accept();
        });
    });
    connect(pair, &QPushButton::clicked, this, [this] {
        Q_EMIT pairWanted();
        accept();
    });
    connect(unpair, &QPushButton::clicked, this, [this] {
        const auto answer = KMessageBox::warningContinueCancel(this,
                                                               i18nc("@info", "To use the program again, you need a new code from the player."),
                                                               i18nc("@title:window", "Unpair this computer?"),
                                                               KGuiItem(i18nc("@action:button", "Unpair"), u"network-disconnect"_s),
                                                               KStandardGuiItem::cancel(),
                                                               {},
                                                               KMessageBox::Notify | KMessageBox::Dangerous);
        if (answer != KMessageBox::Continue) {
            return;
        }
        // The player forgets this computer, if it can be reached.
        const auto forget = [player = m_player](const Answer &) {
            Settings::setPairing({});
            player->start();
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
