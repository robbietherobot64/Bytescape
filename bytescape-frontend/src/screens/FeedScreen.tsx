import FeedLayout from '../components/FeedLayout';

interface Props {
  onExpandChat?: () => void;
}

export default function FeedScreen({ onExpandChat }: Props) {
  return <FeedLayout onExpandChat={onExpandChat} />;
}
