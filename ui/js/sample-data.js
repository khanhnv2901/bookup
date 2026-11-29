// Dữ liệu sách mẫu cho mock (văn bản tự viết cho BookUp, không có bản quyền).
// vi[c] = { t: tiêu đề dịch, p: [đoạn dịch...] } căn 1-1 với chương c.

export const SAMPLE_BOOKS = [
  {
    id: 'the-lantern-keeper-a1b2c3',
    title: 'The Lantern Keeper',
    author: 'Nhóm BookUp (văn bản mẫu)',
    format: 'epub',
    ocr_pages: 0,
    chapters: [
      { title: 'The Island at the Edge of the Map', p: [
        'Marta arrived on the island in the last week of September, when the ferry still ran twice a month. The harbour was nothing more than a stone ramp and a rusted winch, and the only person waiting for her was a boy holding a goat on a rope. "You are the new keeper," he said, as though announcing a weather report.',
        'The lighthouse stood at the far end of a path that the wind had combed flat. It was shorter than she had imagined, whitewashed once and then forgotten, with a lantern room that glittered like a cut jewel against the grey sky. Inside, the air smelled of paraffin, damp wool and old paper.',
        'On the kitchen table lay a notebook left by the previous keeper. Its first page held a single instruction in careful handwriting: "Light at dusk, whatever you think of the sea." Marta read it twice, hung her coat on a nail, and went upstairs to learn how the lamp worked.' ] },
      { title: 'A Winter of Small Repairs', p: [
        'By November the storms had learned her name. Every morning she found something loosened: a shutter, a roof tile, a latch on the oil store. She began to keep a list on the back of the notebook, and the list grew longer faster than she could shorten it.',
        'The boy with the goat, whose name turned out to be Tomas, appeared on Saturdays with bread and gossip. He told her that the keepers before her had each stayed less than two winters. "The island is not unkind," he said, "it just never says thank you."',
        'In December she mended the brass handrail of the spiral stair, polishing it until it showed her a stretched, golden version of her own face. She realised she had stopped counting the days. The work had become a rhythm, and the rhythm had become a kind of company.' ] },
      { title: 'The Ship That Never Signalled', p: [
        'On the longest night of the year a ship appeared on the horizon with no lights at all. Marta watched it through the brass telescope for an hour, expecting a flare, a lamp, a whistle. Nothing came, only the slow, deliberate shape of a hull crossing the beam of her light.',
        'She rang the fog bell until her arms ached, then climbed down and lit the signal fire on the rocks. The ship turned, so gently that she doubted it had moved, and slid back into the dark the way it had come. By dawn there was no sign it had ever existed.',
        'Tomas laughed when she told him, but his laugh stopped halfway. "My grandfather used to say the lamp is not for the ships that are lost," he said. "It is for the ships that are not sure whether they want to be found."' ] },
      { title: 'What the Light Was For', p: [
        'Spring came all at once, in a single warm afternoon that filled the cliffs with birds. Marta carried the notebook out to the rocks and read it from the beginning, every entry, every tide table, every grumble about the oil supply. For the first time she noticed that each keeper had ended their last page in the same way.',
        '"Light at dusk," they had written, one after another, in six different hands. No one had explained why. No one had needed to, because the answer was in the doing, in the climb and the match and the slow bloom of the flame behind the glass.',
        'That evening she lit the lamp early and sat on the stair to watch it turn. Somewhere out beyond the beam, ships were passing that she would never see, carrying people who would never know her name. She found, to her surprise, that this was enough.' ] },
    ],
    vi: [
      { t: 'Hòn đảo nơi rìa bản đồ', p: [
        'Marta đến đảo vào tuần cuối tháng Chín, khi chuyến phà vẫn còn chạy hai lần mỗi tháng. Bến cảng chỉ là một con dốc đá và một chiếc tời gỉ sét, và người duy nhất chờ cô là một cậu bé dắt con dê bằng sợi dây. "Cô là người giữ đèn mới," cậu nói, như thể đang đọc bản tin thời tiết.',
        'Ngọn hải đăng đứng ở cuối con đường mà gió đã chải phẳng. Nó thấp hơn cô tưởng, từng được quét vôi trắng rồi bị bỏ quên, với phòng đèn lấp lánh như viên ngọc cắt trên nền trời xám. Bên trong, không khí có mùi dầu hỏa, len ẩm và giấy cũ.',
        'Trên bàn bếp có cuốn sổ do người giữ đèn trước để lại. Trang đầu chỉ có một chỉ dẫn bằng nét chữ nắn nót: "Thắp đèn lúc hoàng hôn, mặc cho em nghĩ gì về biển." Marta đọc hai lần, treo áo khoác lên đinh, rồi lên gác học cách vận hành ngọn đèn.' ] },
      { t: 'Một mùa đông sửa chữa vặt', p: [
        'Đến tháng Mười Một, những cơn bão đã thuộc tên cô. Sáng nào cô cũng thấy có thứ gì đó lỏng ra: một cánh cửa chớp, một viên ngói, một cái chốt ở kho dầu. Cô bắt đầu ghi danh sách vào mặt sau cuốn sổ, và danh sách dài ra nhanh hơn cô gạch bớt được.',
        'Cậu bé dắt dê, tên là Tomas, xuất hiện vào mỗi thứ Bảy với bánh mì và chuyện phiếm. Cậu bảo những người giữ đèn trước cô ai cũng ở chưa đến hai mùa đông. "Đảo không phải không tử tế," cậu nói, "chỉ là nó chẳng bao giờ nói cảm ơn."',
        'Tháng Mười Hai, cô sửa lại tay vịn bằng đồng của cầu thang xoắn, đánh bóng đến khi nó phản chiếu gương mặt cô, dài ra và vàng óng. Cô nhận ra mình đã thôi đếm ngày. Công việc đã thành nhịp điệu, và nhịp điệu đã thành một dạng bầu bạn.' ] },
      { t: 'Con tàu không bao giờ ra hiệu', p: [
        'Vào đêm dài nhất năm, một con tàu hiện ra ở chân trời mà không có chút đèn nào. Marta quan sát nó qua chiếc kính viễn vọng bằng đồng suốt một giờ, chờ một quả pháo sáng, một ngọn đèn, một hồi còi. Không có gì cả, chỉ có hình thân tàu chậm rãi, cố ý, lướt ngang chùm sáng của cô.',
        'Cô rung chuông sương mù đến mỏi tay, rồi leo xuống đốt lửa tín hiệu trên các mỏm đá. Con tàu quay đầu, nhẹ đến mức cô ngờ rằng nó có chuyển động, rồi trượt về bóng tối theo lối nó đã đến. Đến bình minh, chẳng còn dấu vết nào chứng tỏ nó từng tồn tại.',
        'Tomas bật cười khi nghe cô kể, nhưng tiếng cười tắt giữa chừng. "Ông tôi từng nói ngọn đèn không dành cho những con tàu bị lạc," cậu nói. "Nó dành cho những con tàu chưa chắc mình có muốn được tìm thấy hay không."' ] },
      { t: 'Ánh sáng sinh ra để làm gì', p: [
        'Mùa xuân đến cùng một lúc, trong một buổi chiều ấm khiến vách đá đầy chim. Marta mang cuốn sổ ra bãi đá và đọc từ đầu, từng mục, từng bảng thủy triều, từng lời cằn nhằn về nguồn dầu. Lần đầu tiên cô để ý thấy mỗi người giữ đèn đều kết trang cuối của mình theo cùng một cách.',
        '"Thắp đèn lúc hoàng hôn," họ viết, hết người này đến người khác, bằng sáu nét chữ khác nhau. Không ai giải thích vì sao. Không ai cần giải thích, vì câu trả lời nằm ở việc làm: cú leo thang, que diêm và đóa lửa nở chậm sau lớp kính.',
        'Tối đó cô thắp đèn sớm và ngồi trên cầu thang ngắm nó quay. Đâu đó ngoài chùm sáng, những con tàu đang đi qua mà cô sẽ không bao giờ thấy, chở những người sẽ không bao giờ biết tên cô. Cô thấy, đến ngạc nhiên, rằng như vậy là đủ.' ] },
    ],
    translatedChapters: [0],
  },
  {
    id: 'notes-on-quiet-mornings-d4e5f6',
    title: 'Notes on Quiet Mornings',
    author: 'Nhóm BookUp (văn bản mẫu)',
    format: 'docx',
    ocr_pages: 0,
    chapters: [
      { title: 'Why Mornings Matter', p: [
        'Most people treat the first hour of the day as a corridor, something to hurry through on the way to the real rooms of the house. This book argues the opposite. The first hour is the only part of the day that nobody else has yet claimed.',
        'It does not need to be long, and it certainly does not need to be early. What matters is that it is yours, that it begins slowly, and that you decide what goes into it before the world decides for you.',
        'In the chapters that follow we will look at small, ordinary habits: opening a window, making tea without checking a screen, writing three lines by hand. None of them is difficult. All of them are easy to skip.' ] },
      { title: 'The Kettle Rule', p: [
        'The kettle rule is simple: while the water heats, you do nothing else. You do not read the news, answer a message or plan the day. You stand at the window and watch the steam gather.',
        'Two or three minutes of idleness feel absurdly long at first. The mind protests and offers a list of urgent errands. Let it list them, and then let them go, the way you would let a train pass that you never intended to board.',
        'After a week the pause begins to feel less like waiting and more like arriving. By the second week most people report that the tea tastes better, though nothing about the tea has changed.' ] },
      { title: 'Three Lines by Hand', p: [
        'Keep a small notebook within reach of the kettle. Each morning, write three lines: one thing you are grateful for, one thing you intend to do, and one thing you are willing to leave undone.',
        'The third line is the difficult one, and the most useful. A day with no permitted omissions is a day that will be lost to the first interruption. Naming what can wait protects what cannot.',
        'Do not reread the notebook for a month. Then sit down on a quiet morning and read it from the start, slowly. You will meet a person you half remember, and you may find that you like them.' ] },
    ],
    vi: [
      { t: 'Vì sao buổi sáng quan trọng', p: [
        'Phần lớn mọi người coi giờ đầu tiên trong ngày như một hành lang, thứ để vội vã băng qua trên đường tới những căn phòng thật sự của ngôi nhà. Cuốn sách này lập luận ngược lại. Giờ đầu tiên là phần duy nhất của ngày mà chưa ai khác kịp giành lấy.',
        'Nó không cần dài, và chắc chắn không cần phải sớm. Điều quan trọng là nó thuộc về bạn, nó bắt đầu thong thả, và bạn quyết định điều gì được đưa vào đó trước khi thế giới quyết định thay bạn.',
        'Ở các chương sau, ta sẽ xem xét những thói quen nhỏ, bình thường: mở cửa sổ, pha trà mà không liếc màn hình, viết ba dòng bằng tay. Không việc nào khó. Việc nào cũng dễ bị bỏ qua.' ] },
      { t: 'Quy tắc ấm nước', p: [
        'Quy tắc ấm nước rất đơn giản: khi nước đang đun, bạn không làm gì khác. Không đọc tin tức, không trả lời tin nhắn, không lên kế hoạch cho ngày. Bạn đứng bên cửa sổ và nhìn hơi nước tụ lại.',
        'Hai ba phút rảnh rỗi lúc đầu dài đến phi lý. Tâm trí phản đối và đưa ra một danh sách việc gấp. Cứ để nó liệt kê, rồi để chúng đi, như cách bạn để một chuyến tàu đi qua mà bạn chưa bao giờ định lên.',
        'Sau một tuần, khoảng lặng bắt đầu giống việc đến nơi hơn là chờ đợi. Sang tuần thứ hai, hầu hết mọi người cho biết trà ngon hơn, dù chẳng có gì ở ấm trà thay đổi.' ] },
      { t: 'Ba dòng viết tay', p: [
        'Hãy để một cuốn sổ nhỏ trong tầm tay cạnh ấm nước. Mỗi sáng viết ba dòng: một điều bạn biết ơn, một điều bạn định làm, và một điều bạn sẵn lòng để đó chưa làm.',
        'Dòng thứ ba là dòng khó, và hữu ích nhất. Một ngày không cho phép bỏ sót điều gì sẽ bị cuốn đi ngay trong lần gián đoạn đầu tiên. Gọi tên điều có thể chờ là bảo vệ điều không thể chờ.',
        'Đừng đọc lại cuốn sổ trong một tháng. Rồi vào một buổi sáng yên tĩnh, ngồi xuống đọc nó từ đầu, thật chậm. Bạn sẽ gặp một con người mình nhớ mang máng, và có thể bạn sẽ thấy mình quý họ.' ] },
    ],
    translatedChapters: [],
  },
  {
    id: 'so-tay-van-hanh-g7h8i9',
    title: 'Sổ tay vận hành kho lạnh',
    author: null,
    format: 'pdf',
    ocr_pages: 12,
    chapters: [
      { title: 'Chương 1. Nguyên tắc chung', p: [
        'Kho lạnh phải được giữ ở nhiệt độ ổn định theo từng nhóm hàng. Người vận hành có trách nhiệm kiểm tra nhiệt kế đầu ca và cuối ca, ghi số liệu vào phiếu theo dõi.',
        'Cửa kho chỉ mở khi thật cần thiết và phải đóng ngay sau khi xếp dỡ xong. Mỗi lần mở cửa kéo dài quá hai phút cần được ghi nhận kèm lý do.',
        'Hàng mới nhập phải được xếp phía trong, hàng cũ xếp phía ngoài để bảo đảm nguyên tắc nhập trước xuất trước. Không xếp hàng che kín cửa gió của dàn lạnh.' ] },
      { title: 'Chương 2. Kiểm tra định kỳ', p: [
        'Mỗi tuần một lần, tổ kỹ thuật kiểm tra gioăng cửa, đèn chiếu sáng và độ kín của khu vực sảnh đệm. Phát hiện hư hỏng phải báo ngay cho trưởng ca.',
        'Dàn lạnh được xả đá theo lịch đã niêm yết. Trong thời gian xả đá, không xếp dỡ hàng và không mở cửa chính nếu không có lệnh của người phụ trách.',
        'Các thiết bị báo động nhiệt độ được thử vào ngày đầu mỗi tháng. Kết quả thử được lưu cùng hồ sơ bảo trì trong ít nhất hai năm.' ] },
      { title: 'Chương 3. Xử lý sự cố', p: [
        'Khi mất điện lưới, máy phát dự phòng phải được khởi động trong vòng mười lăm phút. Người trực ca thông báo cho trưởng ca và ghi lại thời điểm mất điện.',
        'Nếu nhiệt độ vượt ngưỡng cho phép quá ba mươi phút, hàng trong khu vực đó phải được cách ly và chờ kết luận của bộ phận chất lượng. Không tự ý xuất hàng.',
        'Mọi sự cố phải được lập biên bản trong ngày, nêu rõ nguyên nhân, thiệt hại và biện pháp khắc phục. Biên bản được gửi cho quản lý kho và lưu trong sổ sự cố.' ] },
    ],
    vi: null,
    translatedChapters: [],
  },
];
