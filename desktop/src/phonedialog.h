// “From a phone”: photos from a phone in the same network come straight into
// the library of this computer, also without the player. The window shows a
// code for the prmp app, and how the phones that read it are getting on.
//
// While it is open, the photo service takes photos in (docs/API.md, “On a
// computer”); it stops a minute after it was last asked to.

#pragma once

#include <QDialog>
#include <QTimer>

class Firewall;
class KMessageWidget;
class Own;
class QLabel;
class QPushButton;
class QVBoxLayout;
struct Answer;

class PhoneDialog : public QDialog
{
    Q_OBJECT

public:
    explicit PhoneDialog(Own *own, QWidget *parent = nullptr);
    ~PhoneDialog() override;

Q_SIGNALS:
    /// Photos came, and the user wants to see them.
    void newWanted();
    /// All that a phone wanted to send is there.
    void photosCame();

protected:
    void changeEvent(QEvent *e) override;

private:
    void ask();
    void heard(const Answer &a);
    void showCode();
    void showPhones(const QJsonArray &phones);
    /// Whether the firewall may be in the way: what to do about it.
    void showFirewall();
    void keepAwake();

    Own *m_own;
    Firewall *m_firewall;
    QTimer m_again;
    QString m_link;
    QLabel *m_code;
    QLabel *m_trouble;
    QLabel *m_waiting;
    QWidget *m_phones;
    QVBoxLayout *m_lines;
    KMessageWidget *m_wall;
    QPushButton *m_see;
    /// So that the computer does not go to sleep meanwhile; 0: it may.
    uint m_awake = 0;
    bool m_done = false;
};
