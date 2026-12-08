import MazeIntro from '../components/MazeIntro'
import InfoHome from '../sections/InfoHome'
import '../App.css'

export default function Home() {
  return (
    <div className="bytescape-home">
      <MazeIntro />
      <InfoHome />
    </div>
  )
}
